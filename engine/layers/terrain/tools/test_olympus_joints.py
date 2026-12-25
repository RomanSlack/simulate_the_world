"""Fast CPU checks. Run with pytest, or pass paired output directories for v4 scores."""
import json
import sys
from pathlib import Path

import numpy as np

import olympus_formations as of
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
    for level, a in ((24, oj.reduce2(fine)), (25, fine), (26, oj.expand(fine))):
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


def formation_parent_errors(root):
    """Decode the actual overlays, including base pages with no replacement."""
    errors = {}
    rows = json.loads((root / "index.json").read_text())["levels"]
    parent = None
    for row in sorted(rows, key=lambda r: r["level"]):
        if "overlay" not in row:
            continue
        level = row["level"]
        s = 2**(23-level)
        # Include both children of each touched parent, even at odd origins.
        i, j = (PI*P//s) & ~1, (PJ*P//s) & ~1
        stop_i = 2 * (((PI+oj.COUNT)*P + 2*s-1) // (2*s))
        stop_j = 2 * (((PJ+oj.COUNT)*P + 2*s-1) // (2*s))
        x, y = (i-bp.BORDER)//P, (j-bp.BORDER)//P
        count = (max(stop_i-x*P, stop_j-y*P) + bp.BORDER + P-1)//P
        pages = oj.read_patch(root / row["file"], level, x, y, count,
                              overlay=root / row["overlay"])
        a = oj.mosaic(pages)
        cells = a[j-y*P:stop_j-y*P, i-x*P:stop_i-x*P]
        if parent is not None:
            px, py = i//2 - origin_i, j//2 - origin_j
            expected = of.coarser(cells, i, j, level)
            ph, pw = expected.shape
            errors[level] = float(np.abs(expected - parent[py:py+ph, px:px+pw]).max())
        parent, origin_i, origin_j = cells, i, j
    return a, errors


def scores(control, study):
    report = {}
    info = json.loads((study / "index.json").read_text())["study"]
    if info["name"] == "terrain-0047-formations":
        h, report["coarse_parent_max_m"] = formation_parent_errors(study)
        expected = False
    else:
        if info["control"]:
            raise ValueError("Expected a jointed study")
        h = oj.mosaic(oj.read_patch(study / "L23.pages", 23, PI-1, PJ-1, oj.COUNT+2))
        expected = True
    if json.loads((control / "index.json").read_text())["study"]["control"] != expected:
        raise ValueError("Expected smooth vs jointed, or jointed vs formations")
    parent = h[P:-P, P:-P]
    for level in info["generated_levels"]:
        s = 2**(level - 23)
        if level == 26:
            # The joint control ends at L25. Predict one smooth child level.
            base = oj.expand(base)
        else:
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
                # Measure how much shadow difference survives averaging to ~8 m.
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


def test_beds_and_stable_ground(monkeypatch):
    monkeypatch.setattr(oj, "COUNT", 2)
    j, i = np.mgrid[:4*P, :4*P]
    np.testing.assert_array_equal(of.formations(2500 + 0.1*i - 0.2*j), 0)
    h = 2500 + 1.7*i + 3*np.sin(j/3)
    d = of.formations(h)
    np.testing.assert_array_equal(d, of.formations(h))
    assert np.max(np.abs(d)) > 1
    np.testing.assert_array_equal(d[:P+12], 0)
    np.testing.assert_array_equal(d[:, -P-12:], 0)


def test_rockfall_conserves_height_and_respects_mask():
    h = np.zeros((11, 11))
    h[5, 5] = 20
    mask = np.ones_like(h)
    mask[:, :5] = 0
    result = of.rockfall(h, mask, np.eye(2))
    assert 0 < result[5, 5] < 20 and result[5, 6] > 0
    assert result.min() >= 0
    np.testing.assert_allclose(result.sum(), h.sum())
    np.testing.assert_array_equal(result[:, :5], h[:, :5])


def test_split_stone(monkeypatch):
    monkeypatch.setattr(oj, "COUNT", 1)
    j, i = np.mgrid[:3*P, :3*P]
    h = 2500 + 1.4*i + 0.2*j
    fine = of.split_stone(h)
    coarse = oj.reduce2(oj.reduce2(oj.reduce2(fine)))
    assert (h - coarse).max() > 0.3
    np.testing.assert_allclose(coarse[:P+8], h[:P+8], atol=1e-9, rtol=0)
    np.testing.assert_allclose(of.split_stone(h*0.1), oj.expand(oj.expand(oj.expand(h*0.1))))
    np.testing.assert_array_equal(of.split_stone(h), fine)
    # The reduced L23 surface, including the material removed by cuts,
    # supplies the data trace against which we fit the L26 boundary.
    oj.fit_rim(fine, coarse, 8)
    np.testing.assert_array_equal(oj.reduce2(oj.reduce2(oj.reduce2(fine)))[P:-P, P:-P],
                                  coarse[P:-P, P:-P])


def test_coarser_odd_origin():
    a = np.ones((2, 3))
    coarse = of.coarser(a, PI*P+1, PJ*P+1, 23)
    np.testing.assert_allclose(coarse, [[0.25, 0.5], [0.25, 0.5]], atol=1e-6)


def test_overlay_crosses_borders(tmp_path):
    lev = bp.Level(23)
    for y in range(2):
        for x in range(2):
            lev.pages[bp.FACE, PI+x, PJ+y] = np.full((P, P), 2500.)
    row = bp.write_level(tmp_path, lev)
    of.overlay(tmp_path, tmp_path, row, [((PI+1)*P-1, (PJ+1)*P-1, np.full((2, 2), -2.))])
    original = oj.read_patch(tmp_path / row["file"], 23, PI, PJ, 2)
    patch = oj.read_patch(tmp_path / row["overlay"], 23, PI, PJ, 2)
    b = bp.BORDER
    np.testing.assert_array_equal(original, 2500)
    for y in range(2):
        for x in range(2):
            r, c = b + (1-y)*P, b + (1-x)*P
            expected = original[y, x].copy()
            expected[r-1:r+1, c-1:c+1] -= 2
            np.testing.assert_allclose(patch[y, x], expected, atol=1e-5, rtol=0)


if __name__ == "__main__":
    print(json.dumps(scores(Path(sys.argv[1]), Path(sys.argv[2])), indent=2))


def test_supported_blocks_and_narrow_peaks():
    edge = 8 * (P + 12)
    h = np.full((2*edge + 192,)*2, 2500.0)
    np.testing.assert_array_equal(of.settle_blocks(h.copy()), h)
    a = h[edge:-edge, edge:-edge]
    a[:, 96:] += np.arange(96) * 0.45
    a[45, 36] += 2
    z = of.settle_blocks(h.copy())
    np.testing.assert_array_equal(of.settle_blocks(h.copy()), z)
    delta = z - h
    assert delta[edge+45, edge+36] < -1.5
    assert delta[edge+96:edge+160, edge+66:edge+92].max() > 0.15
    np.testing.assert_array_equal(delta[:, edge+120:], 0)
    np.testing.assert_array_equal(delta[:edge], 0)
