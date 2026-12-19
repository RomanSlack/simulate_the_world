"""Fast CPU checks. Run with pytest, or pass paired output directories for v4 scores."""
import json
import sys
from pathlib import Path

import numpy as np

import olympus_joints as oj
from olympus_joints import P, PI, PJ, bp


def test_conservative_prediction():
    j, i = np.mgrid[:40, :48]
    for h in (2.3 * i - j, np.sin(i + j) * 10):
        np.testing.assert_allclose(oj.reduce2(oj.expand(h)), h, atol=1e-12)


def test_gentle_ground_and_broken_rock(monkeypatch):
    monkeypatch.setattr(oj, "COUNT", 1)
    j, i = np.mgrid[:3*P, :3*P]
    base, candidate = oj.reconstruct(0.1 * i + 0.2 * j)
    np.testing.assert_array_equal(base, candidate)
    h = 2500 + 1.7 * i + np.sin(j / 2)
    base, candidate = oj.reconstruct(h)
    np.testing.assert_array_equal(candidate, oj.reconstruct(h)[1])
    np.testing.assert_allclose(oj.reduce2(oj.reduce2(candidate)), h, atol=1e-10)
    assert np.std(candidate - base) > 0.001
    np.testing.assert_array_equal(candidate[:4*P], base[:4*P])


def vertices(pages):
    """Each page's 65 x 65 vertices, using the shader's half-cell cubic weights."""
    a = pages
    for axis in (2, 3):
        t = a.swapaxes(axis, 0)
        a = ((-t[:-3] + 9*t[1:-2] + 9*t[2:-1] - t[3:]) / 16).swapaxes(0, axis)
    return a


def check_level(root, level, h):
    s = 2**(level - 23)
    pages = oj.read_patch(root / f"L{level}.pages", level, PI*s, PJ*s, oj.COUNT*s)
    v = vertices(pages)
    shared = max(np.abs(v[:, 1:, :, 0] - v[:, :-1, :, -1]).max(),
                 np.abs(v[1:, :, 0] - v[:-1, :, -1]).max())
    y, x = oj.perimeter(P * oj.COUNT * s)
    py, px = np.minimum(y // P, len(v) - 1), np.minimum(x // P, len(v) - 1)
    edge = v[py, px, y - P*py, x - P*px]
    rim = np.abs(edge - oj.trace(h, s)).max()
    return oj.mosaic(pages), {"shared_max_m": float(shared), "rim_max_m": float(rim)}


def test_encoded_rim_and_page_edges(tmp_path, monkeypatch):
    monkeypatch.setattr(oj, "COUNT", 1)
    j, i = np.mgrid[:3*P, :3*P]
    h = 2560 + 0.9 * i + np.sin(j * 1.7) * np.cos(i * 0.4)
    fine = oj.reconstruct(h)[1]
    for level, a in ((24, oj.reduce2(fine)), (25, fine)):
        oj.write_patch(tmp_path, level, a, h)
        _, errors = check_level(tmp_path, level, h)
        assert max(errors.values()) < 0.003


def shadow(h, step, degrees):
    """Local binary horizon along -j (west-southwest), no distant occluders."""
    projected = h + np.arange(len(h))[:, None] * step * np.tan(np.deg2rad(degrees))
    return np.maximum.accumulate(projected, axis=0) > projected


def test_moving_shadow():
    h = np.zeros((30, 4))
    h[5] = 2
    low, high = shadow(h, 1, 10), shadow(h, 1, 40)
    assert low[15, 0] and not high[15, 0] and high[6, 0]
    assert not low[:6].any()


def scores(control, study):
    for path, expected in ((control, True), (study, False)):
        if json.loads((path / "index.json").read_text())["study"]["control"] != expected:
            raise ValueError("Expected the smooth control first, then the joint study")
    h = oj.mosaic(oj.read_patch(study / "L23.pages", 23, PI-1, PJ-1, oj.COUNT+2))
    parent = h[P:-P, P:-P]
    report = {}
    for level in (24, 25):
        s = 2**(level - 23)
        base, _ = check_level(control, level, h)
        fine, row = check_level(study, level, h)
        # The production contract uses the spherical area of each cell.
        j, i = np.ogrid[:len(fine), :len(fine)]
        w = bp.cell_area_weight(level, PI*P*s+i, PJ*P*s+j)
        err = oj.reduce2(fine*w) / oj.reduce2(w) - parent
        row["parent_max_m"] = float(np.abs(err).max())
        row["rms_change_m"] = float(np.sqrt(((fine - base)**2).mean()))
        step = np.linalg.norm(oj.axes()[:, 1]) / s
        for angle in (5, 20):
            a, b = shadow(base, step, angle), shadow(fine, step, angle)
            row[f"shadow_{angle}deg"] = dict(control=float(a.mean()), study=float(b.mean()),
                                            changed=float((a != b).mean()))
            if s == 4:
                # At ~8 m, how much joint shadow survives averaging even
                # though the coarse height samples themselves are identical?
                change = (b.astype(float) - a).reshape(len(a)//32, 32, -1, 32).mean((1, 3))
                row[f"shadow_{angle}deg"]["mean_abs_8m"] = float(np.abs(change).mean())
        report[level] = row
        parent = fine
    return report


def test_export_pair(tmp_path, monkeypatch):
    monkeypatch.setattr(oj, "COUNT", 1)
    source = tmp_path / "source"
    source.mkdir()
    lev = bp.Level(23)
    j, i = np.mgrid[:P, :P]
    for y in range(-1, 2):
        for x in range(-1, 2):
            lev.pages[bp.FACE, PI+x, PJ+y] = 2500 + 1.4 * (i + P*x) + np.sin((j + P*y) / 2)
    row = bp.write_level(source, lev)
    (source / "index.json").write_text(json.dumps({"levels": [row]}))
    (source / "checkpoints.bin").touch()
    control, study = tmp_path / "control", tmp_path / "study"
    oj.build(source, control, True)
    oj.build(source, study, False)
    assert (study / "L23.pages").samefile(source / "L23.pages")
    for result in scores(control, study).values():
        assert result["parent_max_m"] < 0.003
        assert result["rms_change_m"] > 0.001
    with np.testing.assert_raises(FileExistsError):
        oj.build(source, study, False)
    with np.testing.assert_raises(ValueError):
        scores(study, study)


if __name__ == "__main__":
    print(json.dumps(scores(Path(sys.argv[1]), Path(sys.argv[2])), indent=2))
