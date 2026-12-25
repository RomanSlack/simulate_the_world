"""The rock generator on a small synthetic survey: a gentle hillside with one cliff."""
import argparse
import json

import numpy as np

import wasatch_rock as rock
from wasatch_rock import P, bp, oj


def test_levels_edges_and_quiet_ground(tmp_path, monkeypatch):
    src = tmp_path / "survey"
    src.mkdir()
    x0, y0, n = 936, 8475, 3
    monkeypatch.setattr(rock, "WINDOWS", {"test": (x0, y0, n)})
    a0, b0 = x0 - n // 2, y0 - n // 2
    levels = []
    for level in (21, 22, 23):
        s = 2 ** (level - 21)
        base = bp.Level(level)
        c = (np.arange(P) + 0.5) / P
        for a in range(-1, n * s + 1):
            for b in range(-1, n * s + 1):
                x, y = np.meshgrid((a + c) / s, (b + c) / s)  # L21 pages of about 270 m
                h = 2000 + 40 * x + 500 / (1 + np.exp(-(y - 1.5) * 9)) + 6 * np.cos(25 * x)
                base.pages[bp.FACE, a0 * s + a, b0 * s + b] = h
        levels.append(bp.write_level(src, base))
    (src / "index.json").write_text(json.dumps({"levels": levels}))
    p = argparse.ArgumentParser()
    rock.options(p)
    o = p.parse_args(["--window", "test"])
    for name in ("one", "two"):
        rock.build(src, tmp_path / name, o)
    out = tmp_path / "one"
    for f in out.iterdir():
        if not f.is_symlink() and f.suffix != ".json":
            assert f.read_bytes() == (tmp_path / "two" / f.name).read_bytes(), f.name

    prev = None
    for row in json.loads((out / "index.json").read_text())["levels"]:
        level = row["level"]
        if level == 24:
            continue
        s = 2 ** (level - 21)
        where = (out / row["file"], level, a0 * s, b0 * s, n * s)
        pages = oj.read_patch(*where, out / row["overlay"])
        diff = oj.mosaic(pages) - oj.mosaic(oj.read_patch(*where))
        if prev is not None:  # levels run coarse to fine: a parent is the mean of its children
            np.testing.assert_allclose(oj.reduce2(diff), prev, rtol=0, atol=0.01)
        prev = diff
        b = bp.BORDER  # neighbours store the same heights along their shared edge
        assert np.abs(pages[:, :-1, :, -2 * b:] - pages[:, 1:, :, :2 * b]).max() < 0.02
        assert np.abs(pages[:-1, :, -2 * b:, :] - pages[1:, :, :2 * b, :]).max() < 0.02
    assert np.abs(prev).max() > 2  # the cliff changed
    np.testing.assert_allclose(prev[:P], 0, atol=0.01)  # the gentle foot did not
