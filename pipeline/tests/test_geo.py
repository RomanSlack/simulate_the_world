"""The Python port of planet-shape against the same oracles the Rust crate uses."""
import csv

import numpy as np
import pytest
import s2sphere

from pipeline import REPO, RAW
from pipeline import geo

FIX = REPO / "layers/planet-shape/tests/fixtures"


def _rows(name):
    with open(FIX / name) as f:
        return list(csv.DictReader(line for line in f if not line.startswith("#")))


def test_cells_match_s2_fixture():
    rows = _rows("s2_cells.csv")
    lat = np.array([float(r["lat"]) for r in rows])
    lon = np.array([float(r["lon"]) for r in rows])
    face, i, j, _, _ = geo.latlon_to_cell(lat, lon, 30)
    exp = np.array([[int(r["face"]), int(r["i"]), int(r["j"])] for r in rows])
    bad = (face != exp[:, 0]) | (i != exp[:, 1]) | (j != exp[:, 2])
    # points exactly on a cell boundary can round either way through lat/lon degrees
    assert bad.sum() <= 2, f"{bad.sum()} of {len(rows)} mismatches"


def test_random_cells_match_s2sphere():
    rng = np.random.default_rng(1)
    lat = np.degrees(np.arcsin(rng.uniform(-1, 1, 2000)))
    lon = rng.uniform(-180, 180, 2000)
    for level in (0, 5, 9, 17, 23):
        face, i, j, _, _ = geo.latlon_to_cell(lat, lon, level)
        for k in range(0, 2000, 37):
            cid = s2sphere.CellId.from_lat_lng(s2sphere.LatLng.from_degrees(lat[k], lon[k])).parent(level)
            f, ii, jj, _ = cid.to_face_ij_orientation()
            sh = 30 - level
            assert (face[k], i[k], j[k]) == (f, ii >> sh, jj >> sh)


def test_cell_area_against_s2_exact():
    rng = np.random.default_rng(2)
    for level in (9, 13, 17):
        for _ in range(40):
            face = int(rng.integers(6))
            ii, jj = (int(v) for v in rng.integers(0, 1 << level, 2))
            cid = s2sphere.CellId.from_face_ij(face, ii << (30 - level), jj << (30 - level)).parent(level)
            omega = s2sphere.Cell(cid).exact_area()
            _, _, z = geo.cell_point_normal(face, level, ii, jj)
            exact = omega * geo.mn_radii_product(z)
            ours = geo.cell_area(face, level, ii, jj)
            # midpoint rule error is O(cell^2); level 9 cells are ~18 km
            tol = {9: 2e-5, 13: 1e-7, 17: 2e-9}[level]
            assert abs(ours / exact - 1) < tol, (level, ours / exact - 1)


def test_area_ratio_across_face():
    lv = 10
    n = 1 << lv
    i, j = np.meshgrid(np.arange(n), np.arange(n))
    for face in range(6):
        a = geo.cell_area(face, lv, i, j)
        # S2 exact areas give 2.0917 on the sphere; planet-shape measured up to 2.115 on WGS84
        assert 2.08 < a.max() / a.min() < 2.12


def test_canonical_cell_across_face_edge():
    # the cell one step beyond the +i edge of face 0 is a real cell on another face, and
    # stepping back from it lands on the original edge cell
    lv = 12
    n = 1 << lv
    for j in (0, 5, n // 2, n - 1):
        f, i2, j2 = geo.canonical_cell(0, lv, n, j)
        assert f != 0
        x, y, z = geo.cell_point_normal(f, lv, i2, j2)
        back = geo.normal_to_cell(x, y, z, lv)
        assert back[0] == f
        # its neighbour toward face 0 is the edge cell (0, n-1, j)
        for di, dj in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            ff, ii, jj = geo.canonical_cell(f, lv, i2 + di, j2 + dj)
            if ff == 0:
                assert (ii, jj) == (n - 1, j)


@pytest.mark.skipif(not (RAW / "egm2008/geoids/egm2008-2_5.pgm").exists(), reason="no EGM2008 grid")
def test_geoid_matches_geoideval_fixture():
    rows = _rows("geoid_egm2008.csv")
    g = geo.egm2008()
    lat = np.array([float(r["lat_deg"]) for r in rows])
    lon = np.array([float(r["lon_deg"]) for r in rows])
    cub = np.array([float(r["n_cubic_m"]) for r in rows])
    n = g.n(lat, lon)
    # same tolerance the Rust test uses: Catmull-Rom vs GeoidEval's 12-point cubic
    assert np.max(np.abs(n - cub)) <= 0.01
    twin = n[[r["name"] == "twin_peaks" for r in rows]]
    assert abs(twin[0] - (-16.06)) < 0.01
