"""terrain-0005: local stand-in for the data pipeline's height pyramid.

Converts spike S4's sources (plus their neighbours) into cube-sphere, cell-aligned
height pages that `stw-terrain` reads. The real producer is `pipeline/` (its spec,
data-pipeline-0001, is deferred), so this script follows that spec where it is
written (pipeline/README.md: data levels, area-weighted pyramid, feathering,
Copernicus shift and bias removal) and is honest about where it simplifies.

Sources (all on $STW_DATA, never in git):
  ETOPO 2022 60 arc-second surface   -> level 11, all six faces (B0 backdrop)
  Copernicus GLO-30, 3 x 3 tiles     -> level 19 over 39-42 N, 110-113 W
  USGS 3DEP 1 m, x43y450 + x44y450   -> level 23 (Twin Peaks, Big and Little Cottonwood)

Datum chain (every height written is ellipsoidal, WGS84 ~ ITRF2014, epoch 2020.0):
  ETOPO, Copernicus: h = H(EGM2008) + N_EGM2008 (PROJ grid us_nga_egm08_25)
  Copernicus also: sampled 2.1 m W / 0.6 m S of the cell centre and lowered 1.2 m
    (S4's measured geolocation offset and open-ground bias against the lidar)
  Lidar: H(NAVD88) + N_geoid (GEOID12B for the 2020 QL1 project, GEOID18 for 2023
    Salt Lake County; from the project reports, not the file headers) gives the
    NAD83(2011) ellipsoidal height; the time-dependent Helmert NAD83(2011) ->
    ITRF2014 at epoch 2020.0 moves it 1.3 m horizontally and -0.7 m vertically.

Pages: a page is the 64 x 64 cells of level P under one level-(P-6) node, plus a
2-cell border on every side (68 x 68 samples, cell centres). Samples are u16:
h = offset + scale * q. Coarser levels are area-weighted means of the four
children (sphere cell areas; the WGS84 factor differs by < 1e-6 between
siblings). The finest level of each source is a cubic B-spline *point* sample
of the source at the cell centre, not an area mean (the source spacing is about
equal to the cell size there).

Held-out checkpoints: 0.3% of lidar posts more than FEATHER + 2 posts inside the
data are removed before resampling (each is replaced by the mean of its 8 neighbours) and written, with heights from
an independent per-point forward transform, to checkpoints.bin.

Usage: /data/stw/.venv/bin/python -I build_pages.py [--inject nad83] [--out DIR]
  --inject nad83   skip the NAD83(2011) -> ITRF2014 Helmert in the pages only
                   (negative control: checkpoints must catch it)
"""
import argparse
import json
import os
import struct
import sys
import time
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
import pyproj
import rasterio
from pyproj import Transformer
from scipy import ndimage

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
RAW = STW / "raw"
pyproj.network.set_network_enabled(False)
pyproj.datadir.append_data_dir(str(STW / "proj"))

PAGE = 64
BORDER = 2
SIDE = PAGE + 2 * BORDER
L_GLOBAL, L_COP, L_LIDAR = 11, 19, 23
FACE = 4  # every regional source here is on face 4 (checked below)
EPOCH = 2020.0
COP_SHIFT_E, COP_SHIFT_N, COP_BIAS = 2.1, 0.6, 1.2  # S4: lidar shift (+E, +N) and median bias
FEATHER = 16  # samples, lidar -> Copernicus blend at level 23 (pipeline spec)
HOLDOUT = 0.003
SEED = 20261210
WORKERS = int(os.environ.get("STW_WORKERS", "8"))  # pod: more; the output does not depend on it

COP_TILES = [(lat, lon) for lat in (41, 40, 39) for lon in (113, 112, 111)]  # N{lat} W{lon}, row-major from NW
LIDAR = [  # (path, geoid grid, project tag); earlier entries win where tiles overlap
    (RAW / "usgs_3dep_1m/USGS_1M_12_x43y450_UT_StatewideNCentral_2020_A20.tif", "us_noaa_g2012bu0.tif", 1),
    (RAW / "usgs_3dep_1m/USGS_1M_12_x44y450_UT_StatewideNCentral_2020_A20.tif", "us_noaa_g2012bu0.tif", 1),
    (RAW / "usgs_3dep_1m/USGS_1M_12_x43y450_UT_2023SaltLakeCo_C24.tif", "us_noaa_g2018u0.tif", 2),
]
# terrain-0013: the Valley View standpoint (40.701214 N, 111.858794 W) lies in x42y451,
# outside the two tiles above, where the pages had only Copernicus GLO-30 (a surface
# model: roofs and trees as 12 m hills). Extra 2023 SLCo tiles with --tiles.
SLCO = "usgs_3dep_1m/USGS_1M_12_{}_UT_2023SaltLakeCo_C24.tif"

# ---------------------------------------------------------------- cube mapping
# Port of layers/planet-shape/src/cube.rs (S2 faces, quadratic projection, the
# cube direction read as the geodetic normal). index.json carries check points
# that the Rust crate's tests compare against planet-shape.


def st_to_uv(s):
    return np.where(s >= 0.5, (4.0 * s * s - 1.0) / 3.0, (1.0 - 4.0 * (1.0 - s) ** 2) / 3.0)


def uv_to_st(u):
    return np.where(u >= 0.0, 0.5 * np.sqrt(1.0 + 3.0 * u), 1.0 - 0.5 * np.sqrt(1.0 - 3.0 * u))


def face_uv_to_xyz(face, u, v):
    one = np.ones_like(u)
    return {
        0: (one, u, v), 1: (-u, one, v), 2: (-u, -v, one),
        3: (-one, -v, -u), 4: (v, -one, -u), 5: (v, u, -one),
    }[face]


def face_xyz_to_uv(face, x, y, z):
    return {
        0: (y / x, z / x), 1: (-x / y, z / y), 2: (-x / z, -y / z),
        3: (z / x, y / x), 4: (z / y, -x / y), 5: (-y / z, -x / z),
    }[face]


def cell_latlon(face, level, i, j):
    """Geodetic (lat, lon) in degrees of the centres of cells (i, j) at `level`."""
    n = float(1 << level)
    u = st_to_uv((np.asarray(i, np.float64) + 0.5) / n)
    v = st_to_uv((np.asarray(j, np.float64) + 0.5) / n)
    x, y, z = face_uv_to_xyz(face, u, v)
    return np.degrees(np.arctan2(z, np.hypot(x, y))), np.degrees(np.arctan2(y, x))


def latlon_to_cell(face, level, lat, lon):
    """Fractional cell coordinates (i + 0.5 at a centre) of (lat, lon) on `face`."""
    la, lo = np.radians(lat), np.radians(lon)
    x, y, z = np.cos(la) * np.cos(lo), np.cos(la) * np.sin(lo), np.sin(la)
    u, v = face_xyz_to_uv(face, x, y, z)
    n = float(1 << level)
    return uv_to_st(u) * n, uv_to_st(v) * n


def cell_area_weight(level, i, j):
    """Relative area of cells (i, j) on the unit sphere (gnomonic Jacobian times
    the quadratic's derivative); only ratios between siblings matter."""
    n = float(1 << level)
    xs = (np.asarray(i, np.float64) + 0.5) / n - 0.5
    ys = (np.asarray(j, np.float64) + 0.5) / n - 0.5
    u = 4.0 / 3.0 * xs * (1.0 + np.abs(xs))
    v = 4.0 / 3.0 * ys * (1.0 + np.abs(ys))
    du = 4.0 / 3.0 * (1.0 + 2.0 * np.abs(xs))
    dv = 4.0 / 3.0 * (1.0 + 2.0 * np.abs(ys))
    return du * dv / (1.0 + u * u + v * v) ** 1.5


def page_cells(pi, pj, border=0):
    a = np.arange(-border, PAGE + border)
    ii, jj = np.meshgrid(pi * PAGE + a, pj * PAGE + a)  # [row = j][col = i]
    return ii, jj


# ---------------------------------------------------------------- geoid helpers


def geoid_transformer(grid):
    return Transformer.from_pipeline(
        "+proj=pipeline +step +proj=unitconvert +xy_in=deg +xy_out=rad "
        f"+step +proj=vgridshift +grids={grid} +multiplier=1 "
        "+step +proj=unitconvert +xy_in=rad +xy_out=deg")


def geoid_n(grid, lon, lat):
    lon = np.asarray(lon, np.float64)
    return geoid_transformer(grid).transform(lon, np.asarray(lat, np.float64), np.zeros_like(lon))[2]


class GridSampler:
    """Bilinear interpolation of a smooth field tabulated on a regular lat/lon grid."""

    def __init__(self, lat0, lon0, dlat, dlon, values):
        self.lat0, self.lon0, self.dlat, self.dlon, self.v = lat0, lon0, dlat, dlon, values

    def __call__(self, lat, lon):
        r = (np.asarray(lat) - self.lat0) / self.dlat
        c = (np.asarray(lon) - self.lon0) / self.dlon
        return ndimage.map_coordinates(self.v, [r, c], order=1, mode="nearest")


def egm_sampler(lat_min, lat_max, lon_min, lon_max, step, grid="us_nga_egm08_25.tif"):
    lats = np.arange(lat_min, lat_max + step / 2, step)
    lons = np.arange(lon_min, lon_max + step / 2, step)
    lo, la = np.meshgrid(lons, lats)
    n = geoid_n(grid, lo.ravel(), la.ravel()).reshape(la.shape)
    return GridSampler(lat_min, lon_min, step, step, n)


# ---------------------------------------------------------------- level store


class Level:
    def __init__(self, level):
        self.level = level
        self.pages = {}  # (face, pi, pj) -> float64[64, 64] interior, [row j][col i]

    def get(self, face, i, j):
        """Values at integer cells (any arrays), NaN where no page holds them."""
        out = np.full(np.shape(i), np.nan)
        pi, pj = np.asarray(i) // PAGE, np.asarray(j) // PAGE
        keys = set(zip(pi.ravel().tolist(), pj.ravel().tolist()))
        for k in keys:
            p = self.pages.get((face, k[0], k[1]))
            if p is None:
                continue
            m = (pi == k[0]) & (pj == k[1])
            out[m] = p[np.asarray(j)[m] - k[1] * PAGE, np.asarray(i)[m] - k[0] * PAGE]
        return out


def upsample_from(coarse, face, level, i, j):
    """Catmull-Rom interpolation of `coarse` (a Level) at the centres of level-`level` cells."""
    d = level - coarse.level
    fi = (np.asarray(i, np.float64) + 0.5) / (1 << d) - 0.5
    fj = (np.asarray(j, np.float64) + 0.5) / (1 << d) - 0.5
    i0, j0 = np.floor(fi).astype(np.int64), np.floor(fj).astype(np.int64)
    tx, ty = fi - i0, fj - j0

    def w(t):
        t2, t3 = t * t, t * t * t
        return [0.5 * (-t3 + 2 * t2 - t), 0.5 * (3 * t3 - 5 * t2 + 2), 0.5 * (-3 * t3 + 4 * t2 + t), 0.5 * (t3 - t2)]

    wx, wy = w(tx), w(ty)
    nmax = (1 << coarse.level) - 1
    acc = np.zeros(np.shape(fi))
    for b in range(4):
        row = np.zeros(np.shape(fi))
        for a in range(4):
            v = coarse.get(face, np.clip(i0 - 1 + a, 0, nmax), np.clip(j0 - 1 + b, 0, nmax))
            row += wx[a] * v
        acc += wy[b] * row
    return acc


def mean_from_children(fine, face, pi, pj):
    """Area-weighted 2 x 2 means of `fine` for the page (face, pi, pj) one level up.
    NaN where any child is missing."""
    out = np.full((PAGE, PAGE), np.nan)
    any_child = False
    for qj in range(2):
        for qi in range(2):
            c = fine.pages.get((face, 2 * pi + qi, 2 * pj + qj))
            if c is None:
                continue
            any_child = True
            ii, jj = page_cells(2 * pi + qi, 2 * pj + qj)
            w = cell_area_weight(fine.level, ii, jj)
            s = (c * w).reshape(32, 2, 32, 2).sum(axis=(1, 3))
            ws = w.reshape(32, 2, 32, 2).sum(axis=(1, 3))
            out[qj * 32:(qj + 1) * 32, qi * 32:(qi + 1) * 32] = s / ws
    return out if any_child else None


# ---------------------------------------------------------------- sources


def build_global():
    """ETOPO 2022 60 arc-second surface -> level 11 on all faces."""
    path = RAW / "etopo2022/ETOPO_2022_v1_60s_N90W180_surface.tif"
    with rasterio.open(path) as src:
        H = src.read(1).astype(np.float32)
        tr = src.transform
        aop = src.tags().get("AREA_OR_POINT", "Area")
    # Both registrations: GDAL reports the geotransform of pixel corners; centres at +0.5.
    lat_c0, lon_c0 = tr.f + 0.5 * tr.e, tr.c + 0.5 * tr.a
    print(f"ETOPO {H.shape} AREA_OR_POINT={aop} first centre ({lat_c0:.6f}, {lon_c0:.6f})", flush=True)
    coef = ndimage.spline_filter(np.pad(H, ((0, 0), (8, 8)), mode="wrap"), order=3, output=np.float32)
    egm = egm_sampler(-90.0, 90.0, -180.0, 180.0, 0.1)
    lev = Level(L_GLOBAL)
    n_pages = 1 << (L_GLOBAL - 6)
    for face in range(6):
        for pj in range(n_pages):
            ii, jj = np.meshgrid(np.arange(1 << L_GLOBAL), pj * PAGE + np.arange(PAGE))
            lat, lon = cell_latlon(face, L_GLOBAL, ii, jj)
            r = (lat - lat_c0) / tr.e
            c = (lon - lon_c0) / tr.a + 8
            h = ndimage.map_coordinates(coef, [r, c], order=3, prefilter=False, mode="nearest")
            h = h + egm(lat, lon)
            for pi in range(n_pages):
                lev.pages[(face, pi, pj)] = h[:, pi * PAGE:(pi + 1) * PAGE].astype(np.float64)
    return lev


def cop_mosaic():
    rows = []
    for lat in (41, 40, 39):
        row = []
        for lon in (113, 112, 111):
            p = RAW / f"copernicus_glo30/Copernicus_DSM_COG_10_N{lat}_00_W{lon}_00_DEM.tif"
            with rasterio.open(p) as src:
                assert src.tags().get("AREA_OR_POINT") == "Point" and src.shape == (3600, 3600)
                tr = src.transform
                # GDAL shifts point-registered transforms by half a pixel: centres at whole arc-seconds.
                assert abs(tr.c + 0.5 * tr.a - (-lon)) < 1e-9 and abs(tr.f + 0.5 * tr.e - (lat + 1)) < 1e-9
                row.append(src.read(1).astype(np.float32))
        rows.append(np.hstack(row))
    return np.vstack(rows)  # centre (r, c) at lat 42 - r/3600, lon -113 + c/3600


def build_cop(glob, inject):
    H = cop_mosaic()
    print(f"Copernicus mosaic {H.shape}", flush=True)
    coef = ndimage.spline_filter(H, order=3, output=np.float32)
    del H
    egm = egm_sampler(38.9, 42.1, -113.1, -109.9, 1.0 / 60.0)
    lat_lo, lat_hi, lon_lo, lon_hi = 39.0, 42.0, -113.0, -110.0
    lev = Level(L_COP)
    # page range: bound the region on face 4
    bl = np.linspace(0, 1, 400)
    blat = np.concatenate([lat_lo + 0 * bl, lat_hi + 0 * bl, lat_lo + 3 * bl, lat_lo + 3 * bl])
    blon = np.concatenate([lon_lo + 3 * bl, lon_lo + 3 * bl, lon_lo + 0 * bl, lon_hi + 0 * bl])
    fi, fj = latlon_to_cell(FACE, L_COP, blat, blon)
    pis = range(int(fi.min()) // PAGE, int(fi.max()) // PAGE + 1)
    pjs = range(int(fj.min()) // PAGE, int(fj.max()) // PAGE + 1)
    for pj in pjs:
        ii, jj = np.meshgrid(np.arange(pis.start * PAGE, pis.stop * PAGE), pj * PAGE + np.arange(PAGE))
        lat, lon = cell_latlon(FACE, L_COP, ii, jj)
        assert (np.abs(lat - 40.5) < 30).all()
        # Copernicus content sits about 2 m W/S of the lidar: sample it there.
        slat = lat - COP_SHIFT_N / 110_950.0
        slon = lon - COP_SHIFT_E / (111_320.0 * np.cos(np.radians(lat)))
        r = (42.0 - slat) * 3600.0
        c = (slon + 113.0) * 3600.0
        inside = (r >= 0) & (r <= 10799) & (c >= 0) & (c <= 10799)
        h = ndimage.map_coordinates(coef, [r, c], order=3, prefilter=False, mode="nearest")
        h = h + egm(lat, lon) - COP_BIAS
        h[~inside] = np.nan
        for k, pi in enumerate(pis):
            blk = h[:, k * PAGE:(k + 1) * PAGE]
            if np.isfinite(blk).any():
                if not np.isfinite(blk).all():
                    pii, pjj = page_cells(pi, pj)
                    fill = upsample_from(glob, FACE, L_COP, pii, pjj)
                    blk = np.where(np.isfinite(blk), blk, fill)
                lev.pages[(FACE, pi, pj)] = blk.astype(np.float64)
    print(f"level {L_COP}: {len(lev.pages)} pages", flush=True)
    return lev


def lidar_sources(natural):
    """LIDAR, each with the un-humaned version from `natural` (unhuman_floor.py) when it
    exists: (read path, replaced-weight path or None, geoid grid, tag)."""
    out = []
    for path, grid, tag in LIDAR:
        nat = Path(natural) / f"{path.stem}_natural.tif" if natural else None
        if nat is not None and nat.exists():
            out.append((nat, Path(natural) / f"{path.stem}_w.tif", grid, tag))
        else:
            out.append((path, None, grid, tag))
    return out


def lidar_mosaic(rng, natural=None):
    """NAD83(2011) ellipsoidal heights on the 1 m UTM grid covering every LIDAR tile, plus
    held-out checkpoints. 2020 QL1 wins where both projects have data. Checkpoints are
    drawn only from measured posts (not from posts unhuman_floor.py replaced)."""
    srcs = lidar_sources(natural)
    trs = []
    for path, _, _, _ in srcs:
        with rasterio.open(path) as src:
            tr = src.transform
            assert src.crs.to_epsg() == 26912 and tr.a == 1.0 and tr.e == -1.0, path
            trs.append((tr.c, tr.f, src.shape))
    e0 = min(t[0] for t in trs)
    n0 = max(t[1] for t in trs)  # NW corner (pixel-is-area, 1 m)
    W = int(round(max(t[0] + t[2][1] for t in trs) - e0))
    Hh = int(round(n0 - min(t[1] - t[2][0] for t in trs)))
    h83 = np.full((Hh, W), np.nan, np.float32)
    proj = np.zeros((Hh, W), np.uint8)
    replaced = np.zeros((Hh, W), bool)
    utm_to_nad = Transformer.from_crs("EPSG:6341", "EPSG:6318", always_xy=True)
    for (path, wpath, grid, tag), (te, tn, _) in zip(srcs, trs):
        coff, roff = int(round(te - e0)), int(round(n0 - tn))
        with rasterio.open(path) as src:
            z = src.read(1)
        valid = (z > -1e4)
        # geoid on a 50 m lattice, bilinear to the posts (the grid is smooth at that scale)
        ge = e0 + coff + np.arange(0, z.shape[1] + 50, 50, dtype=np.float64)
        gn = n0 - roff - np.arange(0, z.shape[0] + 50, 50, dtype=np.float64)
        E, N = np.meshgrid(ge, gn)
        lo, la = utm_to_nad.transform(E, N)
        G = geoid_n(grid, lo.ravel(), la.ravel()).reshape(E.shape)
        rr, cc = np.mgrid[0:z.shape[0], 0:z.shape[1]]
        Ng = ndimage.map_coordinates(G, [(rr + 0.5) / 50.0, (cc + 0.5) / 50.0], order=1).astype(np.float32)
        del rr, cc
        sl = (slice(roff, roff + z.shape[0]), slice(coff, coff + z.shape[1]))
        take = valid & ~np.isfinite(h83[sl])
        h83[sl][take] = z[take] + Ng[take]
        proj[sl][take] = tag
        if wpath is not None:
            with rasterio.open(wpath) as src:
                replaced[sl][take] = src.read(1)[take] > 0
        print(f"lidar {path.name}: valid {valid.mean():.3f}, taken {take.mean():.3f}, "
              f"geoid {G.min():.3f}..{G.max():.3f}", flush=True)
        del z, Ng
    # held-out checkpoints: posts away from data edges, outside the feather zone
    # (there the surface is deliberately blended towards Copernicus, not lidar)
    ok = ndimage.distance_transform_edt(np.pad(np.isfinite(h83), 1))[1:-1, 1:-1] > FEATHER + 2
    cand = np.flatnonzero(ok)
    pick = np.sort(rng.choice(cand, size=int(HOLDOUT * cand.size), replace=False))
    # drop picks on or next to replaced posts after drawing, so a build with --natural
    # holds out the same posts as the raw build everywhere else (pages outside the
    # replaced area stay bit-identical)
    pick = pick[~ndimage.binary_dilation(replaced, iterations=2).ravel()[pick]]
    del replaced
    r, c = np.unravel_index(pick, h83.shape)
    nb = np.stack([h83[r + dr, c + dc] for dr in (-1, 0, 1) for dc in (-1, 0, 1) if dr or dc])
    held = h83[r, c].copy()
    tags = proj[r, c].copy()
    h83[r, c] = np.nanmean(nb, axis=0)
    E = e0 + c + 0.5
    N = n0 - r - 0.5
    return h83, (E, N, held, tags), (e0, n0, W, Hh)


def write_checkpoints(out, E, N, h83, tags):
    """Independent forward path, per point: UTM -> NAD83(2011) geographic, then the
    Helmert to ITRF2014 at EPOCH."""
    utm_to_nad = Transformer.from_crs("EPSG:6341", "EPSG:6318", always_xy=True)
    nad_to_itrf = Transformer.from_crs("EPSG:6319", "EPSG:7912", always_xy=True, only_best=True)
    lo, la = utm_to_nad.transform(E, N)
    lo2, la2, h2, _ = nad_to_itrf.transform(lo, la, h83.astype(np.float64), np.full(E.shape, EPOCH))
    rec = np.stack([la2, lo2, h2, tags.astype(np.float64), E, N], axis=1).astype("<f8")
    with open(out / "checkpoints.bin", "wb") as f:
        f.write(rec.tobytes())
    return {"file": "checkpoints.bin", "count": int(len(E)),
            "record": "6 x f64 LE: lat_deg, lon_deg, h_ellipsoidal_m (ITRF2014 @2020.0), project (1 = 2020 QL1, 2 = 2023 SLCo, 3 = 2018 Central QL1, 4 = 2018 Central QL2, 5 = 2023 USFS R4), utm_e, utm_n",
            "dh_mean": float(np.mean(h2 - h83))}


def _lidar_row(args):
    pj, pis, inject, shm = args
    coef = np.load(shm["coef"], mmap_mode="r")
    valid = np.load(shm["valid"], mmap_mode="r")
    e0, n0 = shm["e0"], shm["n0"]
    itrf_to_nad = Transformer.from_crs("EPSG:7912", "EPSG:6319", always_xy=True, only_best=True)
    nad_to_utm = Transformer.from_crs("EPSG:6318", "EPSG:6341", always_xy=True)
    nad_to_itrf = Transformer.from_crs("EPSG:6319", "EPSG:7912", always_xy=True, only_best=True)
    ii, jj = np.meshgrid(np.arange(pis[0] * PAGE, (pis[-1] + 1) * PAGE), pj * PAGE + np.arange(PAGE))
    lat, lon = cell_latlon(FACE, L_LIDAR, ii, jj)
    lat, lon = lat.ravel(), lon.ravel()
    t = np.full(lat.shape, EPOCH)
    if inject == "nad83":
        lo83, la83 = lon, lat  # the classic mistake: NAD83(2011) taken as WGS84
    else:
        lo83, la83, _, _ = itrf_to_nad.transform(lon, lat, np.full(lat.shape, 2500.0), t)
    E, N = nad_to_utm.transform(lo83, la83)
    r = n0 - N - 0.5
    c = E - e0 - 0.5
    inside = (r >= 0) & (r <= coef.shape[0] - 1) & (c >= 0) & (c <= coef.shape[1] - 1)
    h83 = ndimage.map_coordinates(coef, [r, c], order=3, prefilter=False, mode="nearest").astype(np.float64)
    vm = ndimage.map_coordinates(valid, [r, c], order=1, mode="constant", cval=0.0)
    if inject == "nad83":
        h = h83
    else:
        _, _, h, _ = nad_to_itrf.transform(lo83, la83, h83, t)
    h[~inside] = np.nan
    vm[~inside] = 0.0
    return pj, h.reshape(PAGE, -1), vm.reshape(PAGE, -1)


def build_lidar(cop, out, inject, natural=None):
    rng = np.random.default_rng(SEED)
    h83, (E, N, held, tags), (e0, n0, W, Hh) = lidar_mosaic(rng, natural)
    ck = write_checkpoints(out, E, N, held, tags) if inject is None else None
    # validity: distance (in posts) inside the data, for feathering
    # Missing posts are filled with the nearest valid post before the spline
    # prefilter: a constant fill rang into the data near edges (tens of metres).
    valid = np.isfinite(h83)
    dist, idx = ndimage.distance_transform_edt(~valid, return_indices=True)
    fill = h83[idx[0], idx[1]].astype(np.float32)
    del idx
    dist = ndimage.distance_transform_edt(np.pad(valid, 1))[1:-1, 1:-1].astype(np.float32)
    wgt = np.clip(dist / FEATHER, 0.0, 1.0).astype(np.float32)
    del h83, dist
    coef = ndimage.spline_filter(fill, order=3, output=np.float32)
    del fill
    tmp = STW / "derived/terrain/tmp"
    tmp.mkdir(parents=True, exist_ok=True)
    np.save(tmp / "coef.npy", coef)
    np.save(tmp / "valid.npy", wgt)
    shm = {"coef": str(tmp / "coef.npy"), "valid": str(tmp / "valid.npy"), "e0": e0, "n0": n0}
    del coef, wgt
    # page range: the mosaic outline mapped onto face 4 at level 23
    nad = Transformer.from_crs("EPSG:6341", "EPSG:4326", always_xy=True)
    bE = np.concatenate([np.linspace(e0, e0 + W, 300), np.linspace(e0, e0 + W, 300), np.full(300, e0), np.full(300, e0 + W)])
    bN = np.concatenate([np.full(300, n0), np.full(300, n0 - Hh), np.linspace(n0 - Hh, n0, 300), np.linspace(n0 - Hh, n0, 300)])
    blo, bla = nad.transform(bE, bN)
    fi, fj = latlon_to_cell(FACE, L_LIDAR, bla, blo)
    pis = list(range(int(fi.min()) // PAGE, int(fi.max()) // PAGE + 1))
    pjs = list(range(int(fj.min()) // PAGE, int(fj.max()) // PAGE + 1))
    lev = Level(L_LIDAR)
    t0 = time.time()
    with ProcessPoolExecutor(max_workers=WORKERS) as ex:
        for pj, h, vm in ex.map(_lidar_row, [(pj, pis, inject, shm) for pj in pjs]):
            for k, pi in enumerate(pis):
                hb, wb = h[:, k * PAGE:(k + 1) * PAGE], vm[:, k * PAGE:(k + 1) * PAGE]
                if not (wb > 0).any():
                    continue
                if (wb >= 1.0).all() and np.isfinite(hb).all():
                    lev.pages[(FACE, pi, pj)] = hb
                    continue
                pii, pjj = page_cells(pi, pj)
                base = upsample_from(cop, FACE, L_LIDAR, pii, pjj)
                hb = np.where(np.isfinite(hb), hb, base)
                lev.pages[(FACE, pi, pj)] = wb * hb + (1.0 - wb) * base
    print(f"level {L_LIDAR}: {len(lev.pages)} pages in {time.time() - t0:.0f} s", flush=True)
    for f in ("coef.npy", "valid.npy"):
        (tmp / f).unlink()
    return lev, ck


# ---------------------------------------------------------------- pyramid and output


def pyramid(levels):
    """levels: dict level -> Level holding native data. Returns all levels 6..23 with
    every coarser page the area-weighted mean of its children where they exist."""
    out = {}
    finest = max(levels)
    out[finest] = levels[finest]
    for P in range(finest - 1, 5, -1):
        lev = Level(P)
        fine = out[P + 1]
        parents = {(f, pi // 2, pj // 2) for (f, pi, pj) in fine.pages}
        native = levels.get(P)
        if native is not None:
            parents |= set(native.pages)
        for key in parents:
            m = mean_from_children(fine, *key)
            nat = native.pages.get(key) if native is not None else None
            if m is None:
                v = nat
            elif nat is None:
                if np.isnan(m).any():
                    # region edge: cells with no children come from the next coarser native level
                    src = next(levels[q] for q in sorted(levels, reverse=True) if q < P)
                    ii, jj = page_cells(key[1], key[2])
                    m = np.where(np.isnan(m), upsample_from(src, key[0], P, ii, jj), m)
                v = m
            else:
                v = np.where(np.isnan(m), nat, m)
            if v is not None:
                lev.pages[key] = v
        out[P] = lev
        print(f"pyramid level {P}: {len(lev.pages)} pages", flush=True)
    return out


def bordered(lev, key):
    """68 x 68 samples: the page plus 2 cells from its neighbours (edge replicated
    where a neighbour page is missing or off the face)."""
    f, pi, pj = key
    full = np.empty((SIDE, SIDE))
    for dj in (-1, 0, 1):
        for di in (-1, 0, 1):
            nb = lev.pages.get((f, pi + di, pj + dj))
            rs = slice(0, BORDER) if dj < 0 else (slice(BORDER, BORDER + PAGE) if dj == 0 else slice(BORDER + PAGE, SIDE))
            cs = slice(0, BORDER) if di < 0 else (slice(BORDER, BORDER + PAGE) if di == 0 else slice(BORDER + PAGE, SIDE))
            if nb is None:
                full[rs, cs] = np.nan
                continue
            sr = slice(PAGE - BORDER, PAGE) if dj < 0 else (slice(0, PAGE) if dj == 0 else slice(0, BORDER))
            sc = slice(PAGE - BORDER, PAGE) if di < 0 else (slice(0, PAGE) if di == 0 else slice(0, BORDER))
            full[rs, cs] = nb[sr, sc]
    # replicate the nearest valid sample into missing border cells
    if np.isnan(full).any():
        idx = ndimage.distance_transform_edt(np.isnan(full), return_distances=False, return_indices=True)
        full = full[tuple(idx)]
    return full


def write_level(out, lev, keys=None):
    keys = sorted(lev.pages if keys is None else keys)
    return write_samples(out, f"L{lev.level:02d}.pages", lev.level, keys, lambda key: bordered(lev, key))


def write_samples(out, name, level, keys, samples):
    """Encode complete, bordered pages from a pyramid or a local overlay."""
    hdr = bytearray(b"STWTPG01")
    hdr += struct.pack("<III", level, len(keys), SIDE)
    dir_bytes = bytearray()
    payload = bytearray()
    worst = 0.0
    for key in keys:
        s = samples(key)
        lo, hi = float(s.min()), float(s.max())
        scale = max(hi - lo, 1e-3) / 65534.0
        q = np.clip(np.rint((s - lo) / scale), 0, 65534).astype("<u2")
        worst = max(worst, float(np.abs(lo + scale * q.astype(np.float64) - s).max()))
        f, pi, pj = key
        dir_bytes += struct.pack("<IIIffff", f, pi, pj, lo, scale,
                                 float(s[BORDER:-BORDER, BORDER:-BORDER].min()),
                                 float(s[BORDER:-BORDER, BORDER:-BORDER].max()))
        payload += q.tobytes()
    with open(out / name, "wb") as fh:
        fh.write(hdr)
        fh.write(dir_bytes)
        fh.write(payload)
    return {"level": level, "file": name, "pages": len(keys), "quant_err_max_m": worst,
            "bytes": len(hdr) + len(dir_bytes) + len(payload)}


def cached(name, build, *args):
    """Level cache under derived/terrain/cache (float32 pages), so a crash after an
    expensive stage does not repeat it. Delete the cache when a source or this code changes."""
    d = STW / "derived/terrain/cache"
    d.mkdir(parents=True, exist_ok=True)
    f = d / f"{name}.npz"
    if f.exists():
        z = np.load(f)
        lev = Level(int(z["level"]))
        for k, a in zip(map(tuple, z["keys"].tolist()), z["pages"]):
            lev.pages[k] = a.astype(np.float64)
        print(f"{name}: {len(lev.pages)} pages from cache", flush=True)
        return lev
    lev = build(*args)
    keys = sorted(lev.pages)
    np.savez(f, level=lev.level, keys=np.array(keys, np.int64), pages=np.stack([lev.pages[k] for k in keys]).astype(np.float32))
    return lev


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--inject", choices=["nad83"], default=None)
    ap.add_argument("--out", default=None)
    ap.add_argument("--tiles", default="", help="extra 2023 SLCo tiles, e.g. x42y451,x42y450")
    ap.add_argument("--natural", default=None, help="unhuman_floor.py output dir (terrain-0013)")
    ap.add_argument("--lidar", default=None, help="JSON list of {file, geoid, tag} (terrain-0018), "
                    "appended after LIDAR in priority order; files under --lidar-dir")
    ap.add_argument("--lidar-dir", default=str(RAW / "usgs_3dep_1m"))
    a = ap.parse_args()
    if a.lidar:
        have = {p.name for p, _, _ in LIDAR}
        for e in json.loads(Path(a.lidar).read_text()):
            if e["file"] not in have:
                LIDAR.append((Path(a.lidar_dir) / e["file"], e["geoid"], e["tag"]))
    for t in filter(None, a.tiles.split(",")):
        LIDAR.append((RAW / SLCO.format(t), "us_noaa_g2018u0.tif", 2))
    out = Path(a.out) if a.out else STW / ("derived/terrain/v1" if a.inject is None else f"derived/terrain/v1-inject-{a.inject}")
    out.mkdir(parents=True, exist_ok=True)
    t0 = time.time()
    glob = cached("global_L11", build_global)
    print(f"global done {time.time() - t0:.0f} s", flush=True)
    cop = cached("copernicus_L19", build_cop, glob, a.inject)
    print(f"copernicus done {time.time() - t0:.0f} s", flush=True)
    lid, ck = build_lidar(cop, out, a.inject, a.natural)
    print(f"lidar done {time.time() - t0:.0f} s", flush=True)
    levels = pyramid({L_GLOBAL: glob, L_COP: cop, L_LIDAR: lid})
    files = [write_level(out, levels[P]) for P in sorted(levels)]
    # mapping check points for the Rust tests (cell centre -> lat, lon)
    checks = []
    for face, level, i, j in [(4, 23, 1_234_567, 3_456_789), (4, 11, 100, 1500), (0, 6, 3, 60), (2, 19, 77_777, 400_000)]:
        la, lo = cell_latlon(face, level, np.array([i]), np.array([j]))
        checks.append({"face": face, "level": level, "i": i, "j": j, "lat": float(la[0]), "lon": float(lo[0])})
    index = {
        "format": "stw-terrain-pages/1",
        "page_cells": PAGE, "border": BORDER, "side": SIDE,
        "sample": "cell centre; u16 q, h = offset + scale * q; rows along j (v), columns along i (u)",
        "heights": "ellipsoidal metres, WGS84 ~ ITRF2014 at epoch 2020.0",
        "levels": files,
        "native": {"global": L_GLOBAL, "copernicus": L_COP, "lidar": L_LIDAR},
        "inject": a.inject,
        "checkpoints": ck,
        "mapping_checks": checks,
        "datum": __doc__.split("Datum chain")[1].split("Pages:")[0].strip(),
        "build_seconds": round(time.time() - t0, 1),
        "args": sys.argv[1:],
    }
    (out / "index.json").write_text(json.dumps(index, indent=1))
    print(json.dumps(files, indent=1))
    print(f"done in {time.time() - t0:.0f} s -> {out}")


if __name__ == "__main__":
    main()
