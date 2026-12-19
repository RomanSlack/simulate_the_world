"""Fast checks for the valley overlays, including overlapping coarse pages."""
import json

import numpy as np
import pytest

import wasatch_valley as valley
from wasatch_valley import P, bp, oj, overlay


@pytest.mark.parametrize("broad", [False, True])
def test_quiet_ground_and_fade(broad):
    y, x = np.mgrid[:192, :192]
    for h in (2500 + 0.15*x, 900 + 3.5*y):
        np.testing.assert_array_equal(valley.relief(h, 0, 0, 1, True, broad), 0)
    h = 2300 + 3*x + 12*np.cos(y/5)
    d = valley.relief(h, 0, 0, 0.6, True, broad)
    assert np.max(np.abs(d)) > 1
    assert np.max(np.abs(d - valley.relief(h, 0, 0, 0.6, False, broad))) > 1
    np.testing.assert_array_equal(d, valley.relief(h, 0, 0, 0.6, True, broad))
    for _ in range(2):
        d = oj.expand(d)
        np.testing.assert_array_equal(d[:4], 0)
        np.testing.assert_array_equal(d[:, -4:], 0)


def test_shared_coarse_page(tmp_path):
    base = bp.Level(16)
    base.pages[bp.FACE, 12, 13] = np.full((P, P), 2250.)
    row = bp.write_level(tmp_path, base)
    overlay(tmp_path, tmp_path, row, [(12*P+8, 13*P+10, np.full((2, 2), v)) for v in (3., -1.)])
    h = oj.mosaic(oj.read_patch(tmp_path / row["overlay"], 16, 12, 13, 1))
    assert abs(h[10, 8] - 2252) < 0.001
    assert h[9, 8] == 2250


@pytest.mark.parametrize("front", [False, True])
def test_regional_levels(tmp_path, monkeypatch, front):
    src, out = tmp_path / "survey", tmp_path / "study"
    src.mkdir()
    monkeypatch.setattr(valley, "FRONT" if front else "WINDOWS", {"test": (938, 8478, 2), "other": (991, 8460, 2)})
    levels = []
    for level in (21, 22, 23):
        s = 2**(level - 21)
        base = bp.Level(level)
        y, x = np.mgrid[:P, :P]
        for a in range(-s-1, s+1):
            for b in range(-s-1, s+1):
                base.pages[bp.FACE, 938*s+a, 8478*s+b] = 2500 + 4*(a*P+x)/s + 10*np.cos((b*P+y)/(5*s))
        levels.append(bp.write_level(src, base))
    (src / "index.json").write_text(json.dumps({"levels": levels}))
    valley.build(src, out, 0.9, True, "test", broad=True, front=front)
    with pytest.raises(FileExistsError):
        valley.build(src, out, 0.9, True, "test", broad=True, front=front)
    prev = None
    manifest = json.loads((out / "index.json").read_text())
    assert manifest["study"]["peaks"] == ["test"]
    assert manifest["study"]["front"] is front
    for row in manifest["levels"]:
        level = row["level"]
        s = 2**(level-21)
        args = (out / row["file"], level, 937*s, 8477*s, 2*s)
        diff = oj.mosaic(oj.read_patch(*args, out / row["overlay"])) - oj.mosaic(oj.read_patch(*args))
        assert np.max(np.abs(diff)) > 1
        if prev is not None:
            np.testing.assert_allclose(oj.reduce2(diff), prev, rtol=0, atol=0.01)
        prev = diff
