"""Fast checks for the landform step: seams, determinism, quiet ground, debris. CPU only."""
import json

import numba as nb
import numpy as np
import pytest

import landform as lf
from landform import bp, oj

O = lf.Options()
I, J = 59648, 542144  # L21 cell on Mount Olympus


def mountain(n, i, j, level):
    """A ridged test hill, a function of planet-fixed cells only."""
    s = 2.0 ** (21 - level)
    y, x = np.ogrid[j:j + n, i:i + n]
    x, y = (x + 0.5) * s - I, (y + 0.5) * s - J
    return (2500 + 110 * np.abs((x / 37 + 0.3 * np.sin(y / 19)) % 2 - 1) + 60 * np.abs((y / 53) % 2 - 1)
            + 4 * np.sin(x / 2.3 + 1.7 * np.sin(y / 5.1)) + 2.5 * y / 4)


def test_place_matches_the_page_mapping():
    i, j = np.array([I, I + 900, I - 4000]), np.array([J, J - 700, J + 3000])
    lat, lon = bp.cell_latlon(4, 21, i, j)
    ecef = bp.Transformer.from_crs("EPSG:4979", "EPSG:4978", always_xy=True)
    p = np.array(ecef.transform(lon, lat, np.zeros(3))) - lf.BASE[:, None]
    np.testing.assert_allclose([lf.place(a, b, 1 << 21) for a, b in zip(i, j)], (lf.BASIS @ p).T, atol=1e-6)


def test_jacobian_drift_is_small_across_the_range():
    # Slopes use one matrix per level. 25 km away it is still right to about 1%.
    at = lf.jacobian(21)
    for di, dj in ((5000, 0), (0, 5000), (-5000, -5000)):
        i, j = [int(v) for v in bp.latlon_to_cell(4, 21, *lf.ORIGIN)]
        c = np.array([lf.place(i + di + a, j + dj + b, 1 << 21) for a, b in ((0, 0), (64, 0), (0, 64))])
        assert np.abs((c[1:] - c[0]).T / 64 - at).max() / 4.8 < 0.012


@pytest.mark.parametrize("levels", [0, 1, 2])
def test_overlapping_windows_agree_bit_for_bit(levels):
    n, shift = 320, 32
    a, b = [mountain(n, 4 * I + s, 4 * J + s, 23) for s in (0, shift)]
    if levels:
        a, b = [lf.amplify(h, 23, 4 * I + s, 4 * J + s, levels, O) for h, s in ((a, 0), (b, shift))]
        g = lf.guard(levels, O)
    else:
        a, b = [lf.work(h, 23, 4 * I + s, 4 * J + s, O) for h, s in ((a, 0), (b, shift))]
        g = lf.reach(O)
    s, m = shift << levels, n << levels
    assert m - s - 2 * g > 32
    np.testing.assert_array_equal(a[s+g:m-g, s+g:m-g], b[g:m-s-g, g:m-s-g])


def test_massif_windows_agree_bit_for_bit():
    g = lf.massif_guard(O)
    n, s = 2 * g + 96, 40
    (a, la), (b, lb) = [lf.massif(mountain(n, I + q, J + q, 21), 21, I + q, J + q, O) for q in (0, s)]
    np.testing.assert_array_equal(a[s+g:n-g, s+g:n-g], b[g:n-s-g, g:n-s-g])
    np.testing.assert_array_equal(la[s+g:n-g, s+g:n-g], lb[g:n-s-g, g:n-s-g])
    assert la[g:-g, g:-g].max() > 0.2


def test_thread_count_does_not_matter():
    h = mountain(200, 4 * I, 4 * J, 23)
    a = lf.work(h, 23, 4 * I, 4 * J, O)
    keep = nb.get_num_threads()
    nb.set_num_threads(1)
    try:
        np.testing.assert_array_equal(a, lf.work(h, 23, 4 * I, 4 * J, O))
    finally:
        nb.set_num_threads(keep)


def test_quiet_ground_stays_and_the_mountain_stays_put():
    y, x = np.mgrid[:200, :200]
    soil = 1500 + 0.2 * x + 0.1 * y
    assert np.abs(lf.work(soil, 23, 4 * I, 4 * J, O) - soil)[40:-40, 40:-40].max() < 0.05
    h = mountain(384, I, J, 21)  # at 5 m this hill is broken enough to work on
    d = (lf.work(h, 21, I, J, O) - h)[60:-60, 60:-60]
    assert d.std() > 0.2
    # Rule 4: over 32 cells (150 m) the change averages out against its own size.
    means = d[:256, :256].reshape(8, 32, 8, 32).mean((1, 3))
    assert np.abs(means).max() < 0.35 * d.std()


def test_debris_keeps_its_volume_and_rests_under_repose():
    n = 140
    x = np.arange(n, dtype=float)
    h = np.tile(np.where(x < 40, 400 - 8 * x, 80.0), (n, 1))
    dist = np.hypot(lf.N8[:, 0], lf.N8[:, 1])
    supply = np.zeros((n, n))
    supply[50:90, 20:36] = 0.1
    d = lf.debris(h, supply, dist, 30, 400)
    assert d.sum() == pytest.approx(supply.sum() * 30, rel=1e-9)
    foot = (h + d)[70, 41:70]
    assert d[70, 44] > 1 and np.max(foot[:-1] - foot[1:]) < lf.REPOSE * 1.1


def test_tiles_and_pages(tmp_path):
    src, x, y = tmp_path / "survey", I // 64, J // 64
    src.mkdir()
    rows = []
    for level, lo, n in ((21, 9, 18), (22, 4, 16), (23, 8, 24)):
        s = 1 << (level - 21)
        lev = bp.Level(level)
        px, py = x * s - lo, y * s - lo
        h = mountain((n + 2) * 64, (px - 1) * 64, (py - 1) * 64, level)
        for r in range(n + 2):
            for c in range(n + 2):
                lev.pages[4, px - 1 + c, py - 1 + r] = h[r * 64:(r + 1) * 64, c * 64:(c + 1) * 64]
        rows.append(bp.write_level(src, lev))
    (src / "index.json").write_text(json.dumps({"levels": rows}))
    quiet = lambda s: None
    one = lf.change(src, (x, y, 2), O, 1, tile=1, say=quiet)[2]
    two = lf.change(src, (x, y, 2), O, 1, tile=2, say=quiet)[2]
    for a, b in zip(one, two):
        assert np.abs(a).max() > 0.5
        np.testing.assert_array_equal(a, b)
    out = tmp_path / "study"
    lf.build(src, out, (x, y, 2), O, 1)
    index = json.loads((out / "index.json").read_text())
    assert [r["level"] for r in index["levels"]] == [21, 22, 23, 24]
    new = {r["level"]: r for r in index["levels"]}
    # Every coarser page shows the mean of the finer change (rule 4).
    for level, d in ((23, one[0]), (22, oj.reduce2(one[0])), (21, oj.reduce2(oj.reduce2(one[0])))):
        s = 1 << (level - 21)
        args = (out / new[level]["file"], level, (x - 1) * s, (y - 1) * s, 2 * s)
        got = oj.mosaic(oj.read_patch(*args, out / new[level]["overlay"])) - oj.mosaic(oj.read_patch(*args))
        np.testing.assert_allclose(got, d, atol=0.02)
