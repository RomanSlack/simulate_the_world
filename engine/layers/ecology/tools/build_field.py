"""ecology-0005: terrain-conditioned downscaling of LANDFIRE BpS (30 m) to cube-sphere level 21.

Produces the integer community-field pages that `stw-ecology` reads, plus the metrics.

Model (per level-21 cell x, candidate communities c = the BpS classes of the 4 x 4 nearest 30 m
pixels):
    score_c(x) = ln prior_c(x) + lambda * sum_k ln P(bin_k(z_k(x)) | c)
    prior_c(x) = Gaussian-weighted share (sigma_b in pixel units) of those 16 pixel centres with
                 BpS == c                                   (the map itself, smoothed)
    P(bin | c) = per-community histograms (32 quantile bins, Laplace +1) of each predictor
                 aggregated to 30 m, fitted on training tiles only (naive Bayes niche)
Predictors z_k: elevation, heat load index (McCune and Keon 2002, J. Veg. Sci. 13: 603-606,
eq. 3; aspect-driven insolation), topographic position at about 50 m and 300 m (relative
elevation, cold-air pooling), topographic wetness ln(a / tan b) (Beven and Kirkby 1979).
Heights: terrain-0005's level-21 pages (USGS 3DEP 1 m lidar) inside the lidar area, USGS 3DEP
1/3 arc-second bare earth elsewhere (never Copernicus: it is a surface model and carries
present-day canopy, which ecology must not use as an input).
State: the two best communities, w0 = p0 / (p0 + p1) in units of 1/255; w0 = 255 means a pure
cell and then id1 = id0 (canonical form, which the integer interpolation relies on).

lambda and sigma_b are tuned on training tiles by a scale-transfer experiment (BpS degraded to
90 m by 3 x 3 mode, downscaled back to 30 m with 30 m predictors, scored against the real 30 m
map). The acceptance metric `ecology/bps_agreement_30m` (dominant community aggregated to each
30 m pixel vs BpS) is reported on held-out tiles (100 x 100 pixels, 30% by sha256 of the tile
index, never used for fitting).

Outputs under $STW_DATA/derived/ecology/field/v1/ (never in git):
    S<LL>.pages   state pages, levels 12..21, one u32 per cell
    C<LL>.pages   stratum cover pages, levels 12..20, four u32 per cell (8 x u16 Q16)
    index.json    format, levels, sha256, metrics, model parameters
    samples.json  random cells with their expected values (round-trip test for the Rust reader)
    dive/         the same pages cropped to the lidar area (what the local tests and gallery read)
    metrics.json, experiments rows appended to layers/ecology/experiments.jsonl by the caller

Page file: b"STWEPG01", u32 level, u32 n_pages, u32 page_cells (64), u32 words_per_cell,
then n_pages x (u32 face, u32 pi, u32 pj) sorted, then the payload, page after page, cells
row-major (row = j, column = i). State word: id0 | id1 << 10 | w0 << 20, ids 0..1021 are
community_ids.csv rows, 1022 water, 1023 no data. Cover word k holds strata 2k (low 16 bits)
and 2k+1 (high 16 bits).

Pyramid rule (levels 20 .. 12, from the stored level below): cover = round half up of the
area-weighted mean of the children that have data, f64, child areas = cell_area_weight();
state = the two largest exact community area fractions (from level-21 weights, summed with
the same areas; ties to the lower id), w0 = round(255 m0 / (m0 + m1)).

Usage (pod): STW_DATA=/workspace/stw venv-eco/bin/python -I build_field.py [--stage all]
"""
import argparse
import hashlib
import heapq
import json
import os
import struct
import sys
import time
from multiprocessing import Pool
from pathlib import Path

import numpy as np
import rasterio
from pyproj import Transformer
from scipy import ndimage

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common import AOI, DERIVED, ECO_RAW, TABLES, fetch  # noqa: E402

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
# STW_FIELD_WINDOW="i0,j0,ni,nj" (level-21 cells, multiples of 512) builds a small test window
WINDOW = os.environ.get("STW_FIELD_WINDOW")
# STW_FIELD_VERSION names the output directory (v1: raw LANDFIRE BpS; v2: ecology-0009, woody
# communities outside their natural envelope under the city refilled by bps_envelope.py, read
# from STW_FIELD_CLS30 = envelope/cls30_unhumaned.npy). The cache depends only on the grid and
# terrain, so all versions share it.
VERSION = os.environ.get("STW_FIELD_VERSION", "v1")
CLS30 = os.environ.get("STW_FIELD_CLS30")
OUT = DERIVED / "field" / (VERSION if not WINDOW else "test")
CACHE = DERIVED / "field" / ("cache" if not WINDOW else "cache-test")
TERRAIN = STW / "derived" / "terrain" / "v1"
FACE, LEAF = 4, 21
COARSEST = 12
ALIGN = 1 << (LEAF - COARSEST)  # leaf grid origin aligned to whole level-12 cells
PAGE = 64
WATER, NODATA = 1022, 1023
NBINS = 32
TILE = 100  # 30 m pixels per evaluation tile (3 km)
DEM_COG = "https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/13/TIFF/current/{t}/USGS_13_{t}.tif"
WORKERS = int(os.environ.get("STW_WORKERS", "24"))
FEATHER_CELLS = 24  # lidar -> 3DEP blend width at level 21 (about 100 m)


def log(*a):
    print(time.strftime("%H:%M:%S"), *a, flush=True)


# ---------------------------------------------------------------- cube mapping (terrain build_pages.py port)


def st_to_uv(s):
    return np.where(s >= 0.5, (4.0 * s * s - 1.0) / 3.0, (1.0 - 4.0 * (1.0 - s) ** 2) / 3.0)


def uv_to_st(u):
    return np.where(u >= 0.0, 0.5 * np.sqrt(np.maximum(1.0 + 3.0 * u, 0)), 1.0 - 0.5 * np.sqrt(np.maximum(1.0 - 3.0 * u, 0)))


def cell_latlon(level, i, j):
    n = float(1 << level)
    u = st_to_uv((np.asarray(i, np.float64) + 0.5) / n)
    v = st_to_uv((np.asarray(j, np.float64) + 0.5) / n)
    x, y, z = v, -np.ones_like(u), -u  # face 4
    return np.degrees(np.arctan2(z, np.hypot(x, y))), np.degrees(np.arctan2(y, x))


def latlon_to_cell(level, lat, lon):
    la, lo = np.radians(lat), np.radians(lon)
    x, y, z = np.cos(la) * np.cos(lo), np.cos(la) * np.sin(lo), np.sin(la)
    u, v = z / y, -x / y
    n = float(1 << level)
    return uv_to_st(u) * n, uv_to_st(v) * n


def cell_area_weight(level, i, j):
    """Relative unit-sphere area of cells (i, j) at `level` (gnomonic Jacobian times the
    quadratic projection's derivative), same formula as terrain's build_pages.py but with
    d * sqrt(d) instead of d ** 1.5 so the Rust port gives identical f64 bits. Only ratios
    between siblings matter; the WGS84 factor differs by < 1e-6 between siblings."""
    n = float(1 << level)
    xs = (np.asarray(i, np.float64) + 0.5) / n - 0.5
    ys = (np.asarray(j, np.float64) + 0.5) / n - 0.5
    u = 4.0 / 3.0 * xs * (1.0 + np.abs(xs))
    v = 4.0 / 3.0 * ys * (1.0 + np.abs(ys))
    du = 4.0 / 3.0 * (1.0 + 2.0 * np.abs(xs))
    dv = 4.0 / 3.0 * (1.0 + 2.0 * np.abs(ys))
    d = 1.0 + u * u + v * v
    return du * dv / (d * np.sqrt(d))


# ---------------------------------------------------------------- grid


def grid_extent():
    if WINDOW:
        return tuple(int(x) for x in WINDOW.split(","))
    t = np.linspace(0, 1, 400)
    lo = np.r_[AOI[0] + t * (AOI[2] - AOI[0]), np.full(400, AOI[0]), np.full(400, AOI[2]), AOI[0] + t * (AOI[2] - AOI[0])]
    la = np.r_[np.full(400, AOI[1]), AOI[1] + t * (AOI[3] - AOI[1]), AOI[1] + t * (AOI[3] - AOI[1]), np.full(400, AOI[3])]
    i, j = latlon_to_cell(LEAF, la, lo)
    i0, j0 = int(np.floor(i.min())) // ALIGN * ALIGN, int(np.floor(j.min())) // ALIGN * ALIGN
    i1 = -(-int(np.ceil(i.max())) // ALIGN) * ALIGN
    j1 = -(-int(np.ceil(j.max())) // ALIGN) * ALIGN
    return i0, j0, i1 - i0, j1 - j0


def cached(name, fn):
    p = CACHE / f"{name}.npy"
    if p.exists():
        return np.load(p, mmap_mode="r")
    a = fn()
    CACHE.mkdir(parents=True, exist_ok=True)
    np.save(p.with_suffix(".tmp.npy"), a)
    os.replace(p.with_suffix(".tmp.npy"), p)
    return np.load(p, mmap_mode="r")


def latlon_grid(G):
    i0, j0, ni, nj = G
    lat = np.empty((nj, ni), np.float64)
    lon = np.empty((nj, ni), np.float64)
    ii = np.arange(i0, i0 + ni)
    for r in range(nj):
        lat[r], lon[r] = cell_latlon(LEAF, ii, np.full(ni, j0 + r))
    return lat, lon


# ---------------------------------------------------------------- inputs


def bps_classes():
    """Raster value -> community id (community_ids.csv row), water -> WATER."""
    import csv
    lut = {11: WATER}
    for r in csv.DictReader(open(TABLES / "community_ids.csv", newline="")):
        for v in r["raster_values"].split(";"):
            lut[int(v)] = int(r["id"])
    return lut


def load_bps():
    with rasterio.open(DERIVED / "aoi" / "bps.tif") as s:
        a = s.read(1)
        tr, crs = s.transform, s.crs
    lut = bps_classes()
    cls = np.full(a.shape, NODATA, np.int32)
    for v, c in lut.items():
        cls[a == v] = c
    if CLS30:
        alt = np.load(CLS30).astype(np.int32)
        assert alt.shape == cls.shape and ((alt == NODATA) == (cls == NODATA)).all()
        log(f"community map from {CLS30}: {int((alt != cls).sum())} of {cls.size} pixels differ from BpS")
        cls = alt
    return cls, tr, crs


def pixel_coords(lat, lon, tr, crs):
    """Fractional BpS pixel coordinates with pixel centres at integers."""
    t = Transformer.from_crs("EPSG:4326", crs, always_xy=True)
    col = np.empty(lat.shape, np.float32)
    row = np.empty(lat.shape, np.float32)
    step = 256
    for r in range(0, lat.shape[0], step):
        x, y = t.transform(lon[r:r + step], lat[r:r + step])
        col[r:r + step] = (x - tr.c) / tr.a - 0.5
        row[r:r + step] = (y - tr.f) / tr.e - 0.5
    return col, row


def dem13(lat, lon):
    """3DEP 1/3 arc-second (NAVD88 m), cubic spline at the leaf centres."""
    out = np.full(lat.shape, np.nan, np.float32)
    for t in ("n41w112", "n41w113"):
        p = ECO_RAW / "3dep13" / f"USGS_13_{t}.tif"
        fetch(DEM_COG.format(t=t), p, source="USGS 3DEP 1/3 arc-second DEM", license_class="pd")
        with rasterio.open(p) as s:
            tr = s.transform
            c = (lon - tr.c) / tr.a - 0.5
            r = (lat - tr.f) / tr.e - 0.5
            inside = (c >= 2) & (c < s.width - 3) & (r >= 2) & (r < s.height - 3)
            if not inside.any():
                continue
            r0, r1 = int(np.floor(r[inside].min())) - 3, int(np.ceil(r[inside].max())) + 4
            c0, c1 = int(np.floor(c[inside].min())) - 3, int(np.ceil(c[inside].max())) + 4
            win = rasterio.windows.Window(c0, r0, c1 - c0, r1 - r0)
            a = s.read(1, window=win).astype(np.float64)
            a[a < -1000] = np.nan
            a = np.where(np.isnan(a), np.nanmean(a), a)
            coef = ndimage.spline_filter(a, order=3)
            for k in range(0, lat.shape[0], 512):
                m = inside[k:k + 512]
                if m.any():
                    v = ndimage.map_coordinates(coef, [r[k:k + 512][m] - r0, c[k:k + 512][m] - c0], order=3, prefilter=False)
                    blk = out[k:k + 512]
                    blk[m] = v
    log("3DEP 1/3 sampled, nan cells:", int(np.isnan(out).sum()))
    return out


def terrain_l21(G):
    """terrain-0005 level-21 heights (ellipsoidal) on the leaf grid, NaN where no page."""
    i0, j0, ni, nj = G
    out = np.full((nj, ni), np.nan, np.float32)
    with open(TERRAIN / "L21.pages", "rb") as f:
        assert f.read(8) == b"STWTPG01"
        level, n, side = struct.unpack("<III", f.read(12))
        assert level == 21 and side == PAGE + 4
        dirs = [struct.unpack("<IIIffff", f.read(28)) for _ in range(n)]
        for (face, pi, pj, lo, scale, _, _) in dirs:
            q = np.frombuffer(f.read(side * side * 2), "<u2").reshape(side, side)
            if face != FACE:
                continue
            ci, cj = pi * PAGE - i0, pj * PAGE - j0
            if ci < 0 or cj < 0 or ci + PAGE > ni or cj + PAGE > nj:
                continue
            out[cj:cj + PAGE, ci:ci + PAGE] = lo + scale * q[2:2 + PAGE, 2:2 + PAGE].astype(np.float64)
    return out


def heights(G, lat, lon):
    h13 = dem13(lat, lon)
    hl = terrain_l21(G)
    has = ~np.isnan(hl)
    log("lidar cells at level 21:", int(has.sum()))
    # distance (cells) inside the lidar page area; terrain feathers its own lidar edge to
    # Copernicus over the outer samples, so blend to 3DEP 1/3 well inside
    d = ndimage.distance_transform_edt(has)
    core = d > FEATHER_CELLS + 8
    off = float(np.nanmedian((hl - h13)[core]))
    log(f"lidar - 3DEP offset (ellipsoid vs NAVD88, median over the core) {off:.2f} m")
    w = np.clip((d - 8) / FEATHER_CELLS, 0, 1).astype(np.float32)
    h = np.where(has, w * (hl - off) + (1 - w) * h13, h13)
    return h.astype(np.float32), w


# ---------------------------------------------------------------- predictors


def metric_axes(lat, lon):
    """East and north components (m) of one cell step along i and along j."""
    a, e2 = 6378137.0, 6.69437999014e-3
    la = np.radians(lat)
    s = np.sin(la)
    N = a / np.sqrt(1 - e2 * s * s)
    M = a * (1 - e2) / (1 - e2 * s * s) ** 1.5
    dlat_i, dlat_j = np.gradient(np.radians(lat), axis=1), np.gradient(np.radians(lat), axis=0)
    dlon_i, dlon_j = np.gradient(np.radians(lon), axis=1), np.gradient(np.radians(lon), axis=0)
    cosl = np.cos(la)
    return (N * cosl * dlon_i, M * dlat_i, N * cosl * dlon_j, M * dlat_j)


def slope_aspect(h, lat, lon, smooth):
    hs = ndimage.gaussian_filter(h.astype(np.float64), smooth) if smooth > 0 else h.astype(np.float64)
    dh_di = np.gradient(hs, axis=1)
    dh_dj = np.gradient(hs, axis=0)
    ei, ni_, ej, nj_ = metric_axes(lat, lon)
    det = ei * nj_ - ni_ * ej
    dh_de = (dh_di * nj_ - dh_dj * ni_) / det
    dh_dn = (dh_dj * ei - dh_di * ej) / det
    slope = np.arctan(np.hypot(dh_de, dh_dn))
    aspect = np.degrees(np.arctan2(-dh_de, -dh_dn)) % 360.0  # downslope direction, clockwise from north
    return slope, aspect, float(np.median(np.hypot(ei, ni_))), float(np.median(np.hypot(ej, nj_)))


def heat_load(slope, aspect, lat):
    """McCune and Keon 2002 eq. 3 (folded aspect about NE-SW), returns HLI (not log)."""
    L, S = np.radians(lat), slope
    A = np.radians(np.abs(180.0 - np.abs(aspect - 225.0)))
    lnh = (-1.467 + 1.582 * np.cos(L) * np.cos(S) - 1.5 * np.cos(A) * np.sin(S) * np.sin(L)
           - 0.262 * np.sin(L) * np.sin(S) + 0.607 * np.sin(A) * np.sin(S))
    return np.exp(lnh)


def _flow(h, cell_m):
    import numba

    @numba.njit(cache=False)
    def fill_and_route(h):
        ny, nx = h.shape
        f = h.copy()
        closed = np.zeros((ny, nx), np.bool_)
        heap = [(np.float64(0.0), np.int64(0))]
        heap.pop()
        for y in range(ny):
            for x in range(nx):
                if y == 0 or x == 0 or y == ny - 1 or x == nx - 1:
                    closed[y, x] = True
                    heapq.heappush(heap, (f[y, x], np.int64(y * nx + x)))
        while len(heap) > 0:
            hc, c = heapq.heappop(heap)
            cy, cx = c // nx, c % nx
            for dy in (-1, 0, 1):
                for dx in (-1, 0, 1):
                    if dy == 0 and dx == 0:
                        continue
                    yy, xx = cy + dy, cx + dx
                    if yy < 0 or xx < 0 or yy >= ny or xx >= nx or closed[yy, xx]:
                        continue
                    closed[yy, xx] = True
                    if f[yy, xx] <= hc:
                        f[yy, xx] = hc + 1e-6
                    heapq.heappush(heap, (f[yy, xx], np.int64(yy * nx + xx)))
        rec = np.full(ny * nx, -1, np.int64)
        for y in range(1, ny - 1):
            for x in range(1, nx - 1):
                best, bi = 0.0, -1
                for dy in (-1, 0, 1):
                    for dx in (-1, 0, 1):
                        if dy == 0 and dx == 0:
                            continue
                        dist = 1.4142135623730951 if dy != 0 and dx != 0 else 1.0
                        g = (f[y, x] - f[y + dy, x + dx]) / dist
                        if g > best:
                            best, bi = g, (y + dy) * nx + x + dx
                rec[y * nx + x] = bi
        return f, rec

    @numba.njit(cache=False)
    def accumulate(order, rec):
        acc = np.ones(rec.shape[0], np.float64)
        for c in order:
            r = rec[c]
            if r >= 0:
                acc[r] += acc[c]
        return acc

    f, rec = fill_and_route(h.astype(np.float64))
    order = np.argsort(-f, axis=None, kind="stable")
    acc = accumulate(order, rec).reshape(h.shape)
    return acc * cell_m  # specific catchment area (m^2 / m) along a cell width


def predictors(G, lat, lon, h):
    nj, ni = h.shape
    slope, aspect, mi, mj = slope_aspect(h, lat, lon, smooth=1.0)
    log(f"level-21 cell {mi:.2f} m (i) x {mj:.2f} m (j)")
    hli = heat_load(slope, aspect, lat).astype(np.float32)
    tpi50 = (h - ndimage.gaussian_filter(h, 12.0)).astype(np.float32)
    # level-19 (4 x 4 leaves) for the 300 m relative elevation and the wetness index
    h19 = h.reshape(nj // 4, 4, ni // 4, 4).mean(axis=(1, 3))
    lat19 = lat.reshape(nj // 4, 4, ni // 4, 4).mean(axis=(1, 3))
    lon19 = lon.reshape(nj // 4, 4, ni // 4, 4).mean(axis=(1, 3))
    tpi300_19 = h19 - ndimage.gaussian_filter(h19, 18.0)
    s19, _, mi19, mj19 = slope_aspect(h19, lat19, lon19, smooth=0.0)
    sca = _flow(h19, 0.5 * (mi19 + mj19))
    twi19 = np.log(sca / np.maximum(np.tan(s19), 1e-3))
    log("flow routing done; TWI p5/p50/p95", np.percentile(twi19, [5, 50, 95]).round(2))
    jj, ii = np.mgrid[0:nj, 0:ni].astype(np.float32)
    coords = [(jj - 1.5) / 4.0, (ii - 1.5) / 4.0]
    tpi300 = ndimage.map_coordinates(tpi300_19, coords, order=1, mode="nearest").astype(np.float32)
    twi = ndimage.map_coordinates(twi19, coords, order=1, mode="nearest").astype(np.float32)
    return np.stack([h.astype(np.float32), hli, tpi50, tpi300, twi])


PRED_NAMES = ["elev_m", "heat_load", "tpi50_m", "tpi300_m", "twi"]


# ---------------------------------------------------------------- model


def tiles_heldout(shape):
    nr, nc = -(-shape[0] // TILE), -(-shape[1] // TILE)
    ho = np.zeros((nr, nc), bool)
    for r in range(nr):
        for c in range(nc):
            ho[r, c] = int(hashlib.sha256(f"ecology-0005 tile {r} {c}".encode()).hexdigest(), 16) % 10 < 3
    return np.kron(ho, np.ones((TILE, TILE), bool))[:shape[0], :shape[1]]


def fit_niche(z30, cls, train, edges=None):
    """Per-class naive-Bayes log histograms LL[c, k, b] (c over 0..1023)."""
    K = z30.shape[0]
    m = train & (cls != NODATA) & np.isfinite(z30).all(axis=0)
    if edges is None:
        edges = np.stack([np.quantile(z30[k][m], np.linspace(0, 1, NBINS + 1)[1:-1]) for k in range(K)])
    LL = np.zeros((1024, K, NBINS), np.float32)
    c = cls[m]
    for k in range(K):
        b = np.searchsorted(edges[k], z30[k][m])
        n = np.zeros((1024, NBINS))
        np.add.at(n, (c, b), 1)
        LL[:, k, :] = np.log((n + 1.0) / (n.sum(axis=1, keepdims=True) + NBINS))
    return LL, edges


def binned(z, edges):
    return np.stack([np.searchsorted(edges[k], z[k]).astype(np.uint8) for k in range(z.shape[0])])


def downscale(colf, rowf, coarse, bins, LL, lam, sigma, zf=None, zc=None, tau=None):
    """colf/rowf: fractional coordinates in the coarse map (centres at integers), flat arrays.
    bins: (K, n) predictor bins. Joint-bilateral range term (Kopf et al. 2007) when tau is
    finite: each neighbour pixel's weight is multiplied by exp(-|zf(x) - zc(n)|^2 / 2 tau^2),
    zf (F, n) the fine standardized features, zc (F, H, W) the coarse ones.
    Returns id0, id1 (int32), w0 (uint8)."""
    n = colf.shape[0]
    H, W = coarse.shape
    c0 = np.floor(colf).astype(np.int64) - 1
    r0 = np.floor(rowf).astype(np.int64) - 1
    cls = np.empty((n, 16), np.int32)
    w = np.empty((n, 16), np.float32)
    for b in range(4):
        for a in range(4):
            cc, rr = c0 + a, r0 + b
            ok = (cc >= 0) & (cc < W) & (rr >= 0) & (rr < H)
            v = np.where(ok, coarse[np.clip(rr, 0, H - 1), np.clip(cc, 0, W - 1)], NODATA)
            dx, dy = colf - cc, rowf - rr
            ww = np.exp(-(dx * dx + dy * dy) / (2.0 * sigma * sigma))
            if tau is not None and np.isfinite(tau):
                d2 = np.zeros(n, np.float32)
                ri, ci = np.clip(rr, 0, H - 1), np.clip(cc, 0, W - 1)
                for f in range(zf.shape[0]):
                    d = zf[f] - zc[f][ri, ci]
                    d2 += d * d
                ww = ww * np.exp(-d2 / (2.0 * tau * tau))
            ww = np.where((v == NODATA) | ~ok, 0.0, ww)
            cls[:, b * 4 + a] = v
            w[:, b * 4 + a] = ww
    tot = w.sum(axis=1, keepdims=True)
    tot[tot == 0] = 1
    w /= tot
    same = cls[:, :, None] == cls[:, None, :]
    prior = (w[:, None, :] * same).sum(axis=2)  # prior of each slot's class
    ll = np.zeros((n, 16), np.float32)
    if lam != 0:
        for k in range(bins.shape[0]):
            ll += LL[cls, k, bins[k][:, None].astype(np.int64)]
    with np.errstate(divide="ignore", invalid="ignore", over="ignore"):
        return _top2(cls, prior, ll, lam)


def _top2(cls, prior, ll, lam):
    n = cls.shape[0]
    score = np.where(prior > 0, np.log(np.maximum(prior, 1e-12)) + lam * ll, -np.inf)
    s1 = np.argmax(score, axis=1)
    id0 = cls[np.arange(n), s1]
    m1 = score[np.arange(n), s1]
    score2 = np.where(cls == id0[:, None], -np.inf, score)
    s2 = np.argmax(score2, axis=1)
    m2 = score2[np.arange(n), s2]
    single = ~np.isfinite(m2)
    id1 = np.where(single, id0, cls[np.arange(n), s2])
    p0 = 1.0 / (1.0 + np.exp(np.where(single, -50.0, m2 - m1)))
    w0 = np.rint(255.0 * p0).astype(np.int64)
    w0 = np.where(single, 255, np.maximum(w0, 128)).astype(np.uint8)
    id1 = np.where(w0 == 255, id0, id1)  # canonical: a pure cell names one community
    nod = ~np.isfinite(m1)
    id0 = np.where(nod, NODATA, id0)
    id1 = np.where(nod, NODATA, id1)
    return id0.astype(np.int32), id1.astype(np.int32), w0


def mode3(cls):
    """BpS degraded to 3 x 3 blocks by mode (ties to the lower id), NODATA where none."""
    H, W = (cls.shape[0] // 3) * 3, (cls.shape[1] // 3) * 3
    b = cls[:H, :W].reshape(H // 3, 3, W // 3, 3).transpose(0, 2, 1, 3).reshape(H // 3, W // 3, 9)
    best = np.full(b.shape[:2], NODATA, np.int32)
    bestn = np.zeros(b.shape[:2], np.int32)
    for s in range(9):
        v = b[:, :, s]
        nv = (b == v[:, :, None]).sum(axis=2)
        better = (v != NODATA) & ((nv > bestn) | ((nv == bestn) & (v < best)))
        best = np.where(better, v, best)
        bestn = np.where(better, nv, bestn)
    return best


# ---------------------------------------------------------------- parallel leaf scoring

_G = {}


def _score_rows(args):
    r0, r1, lam, sigma, tau, feats = args
    g = _G
    col = g["col"][r0:r1].ravel()
    row = g["row"][r0:r1].ravel()
    bins = g["bins"][:, r0:r1].reshape(g["bins"].shape[0], -1)
    zf = zc = None
    if tau is not None and np.isfinite(tau):
        zf = np.stack([np.asarray(g["z"][f, r0:r1]).ravel() / g["sc"][f] for f in feats]).astype(np.float32)
        zc = g["z30s"][list(feats)]
    id0, id1, w0 = downscale(col, row, g["cls30"], bins, g["LL"], lam, sigma, zf, zc, tau)
    shp = (r1 - r0, g["col"].shape[1])
    return r0, id0.reshape(shp), id1.reshape(shp), w0.reshape(shp)


def score_leaves(col, row, bins, cls30, LL, lam, sigma, valid, tau=None, feats=(), z=None, z30s=None, sc=None):
    nj, ni = col.shape
    _G.update(col=col, row=row, bins=bins, cls30=cls30, LL=LL, z=z, z30s=z30s, sc=sc)
    id0 = np.full((nj, ni), NODATA, np.int32)
    id1 = np.full((nj, ni), NODATA, np.int32)
    w0 = np.zeros((nj, ni), np.uint8)
    step = 64
    jobs = [(r, min(r + step, nj), lam, sigma, tau, tuple(feats)) for r in range(0, nj, step)]
    with Pool(WORKERS) as pool:
        for r0, a, b, c in pool.imap_unordered(_score_rows, jobs):
            id0[r0:r0 + a.shape[0]], id1[r0:r0 + a.shape[0]], w0[r0:r0 + a.shape[0]] = a, b, c
    id0[~valid], id1[~valid], w0[~valid] = NODATA, NODATA, 0
    return id0, id1, w0


def agreement(id0, id1, w0, pix, cls30, heldout30, valid, min_leaves=40):
    """Dominant community per 30 m pixel (sum of leaf weights) vs BpS."""
    npix = cls30.size
    p = pix[valid]
    a, b, w = id0[valid].astype(np.int64), id1[valid].astype(np.int64), w0[valid].astype(np.float64)
    used = np.unique(np.r_[a, b])
    cmap = np.zeros(1024, np.int64)
    cmap[used] = np.arange(len(used))
    ncls = len(used)
    mass = np.bincount(p * ncls + cmap[a], weights=w, minlength=npix * ncls)
    mass += np.bincount(p * ncls + cmap[b], weights=255.0 - w, minlength=npix * ncls)
    mass = mass.reshape(npix, ncls)
    dom = used[mass.argmax(axis=1)]
    dom = np.where(mass.max(axis=1) > 0, dom, NODATA)
    nleaf = np.bincount(p, minlength=npix)
    truth = cls30.ravel()
    ok = (nleaf >= min_leaves) & (truth != NODATA)
    ho = heldout30.ravel()
    agree = dom == truth
    res = {
        "heldout": float(agree[ok & ho].mean()), "train": float(agree[ok & ~ho].mean()),
        "all": float(agree[ok].mean()), "pixels_heldout": int((ok & ho).sum()), "pixels_train": int((ok & ~ho).sum()),
    }
    # leaf area whose dominant differs from the BpS of the pixel containing its centre
    own = truth[p]
    res["leaf_area_reassigned"] = float((a != own).mean())
    vm = truth[p] != WATER
    res["leaf_area_reassigned_land"] = float((a[vm] != own[vm]).mean())
    res["ecotone_leaves_w0_lt_230"] = float((w < 230).mean())
    return res, dom.reshape(cls30.shape)


# ---------------------------------------------------------------- pyramid and pages


def cover_table():
    import csv
    T = np.zeros((1024, 8), np.int64)
    for r in csv.DictReader(open(TABLES / "community_ids.csv", newline="")):
        T[int(r["id"])] = [int(r[k]) for k in r if k.startswith("cover_")]
    return T


def leaf_cover(id0, id1, w0, T):
    """Runtime rule (stw-ecology `blend_cover`): (w0 T[id0] + (255 - w0) T[id1] + 127) / 255."""
    w = w0.astype(np.int64)[..., None]
    a = np.where(id0[..., None] >= WATER, 0, T[np.minimum(id0, 1023)])
    b = np.where(id1[..., None] >= WATER, 0, T[np.minimum(id1, 1023)])
    return ((w * a + (255 - w) * b + 127) // 255).astype(np.uint16)


def area_grid(level, i0, j0, ni, nj):
    ii = np.arange(i0, i0 + ni)
    out = np.empty((nj, ni), np.float64)
    for r in range(nj):
        out[r] = cell_area_weight(level, ii, np.full(ni, j0 + r))
    return out


def pack_state(id0, id1, w0):
    return (id0.astype(np.uint32) | (id1.astype(np.uint32) << 10) | (w0.astype(np.uint32) << 20))


def pyramid(id0, id1, w0, G):
    """Levels 21..12: state (packed u32) and cover (8 x u16) dense arrays plus origins."""
    i0, j0, ni, nj = G
    T = cover_table()
    valid = id0 != NODATA
    levels = {LEAF: {"state": pack_state(id0, id1, w0), "cover": leaf_cover(id0, id1, w0, T),
                     "valid": valid, "origin": (i0, j0)}}
    # community masses per level-20 cell, exact (area x weight), from the leaves
    a21 = area_grid(LEAF, i0, j0, ni, nj)
    ids = np.unique(np.r_[id0[valid], id1[valid]])
    log("communities in the field:", len(ids))
    pos = np.full(1024, -1, np.int64)
    pos[ids] = np.arange(len(ids))
    mass = None
    cov, val = levels[LEAF]["cover"].astype(np.float64), valid
    area = a21
    for L in range(LEAF - 1, COARSEST - 1, -1):
        sh = (nj >> (LEAF - L), ni >> (LEAF - L))
        if mass is None:
            K = len(ids)
            mass = np.zeros(sh[0] * sh[1] * K, np.float64)
            for r in range(0, nj, 2048):  # row bands keep the temporaries small
                v_ = valid[r:r + 2048]
                rr_, cc_ = np.nonzero(v_)
                ci = (rr_ >> 1) * sh[1] + (cc_ >> 1)  # r is even: band-local coarse cell
                w = w0[r:r + 2048][v_].astype(np.float64) / 255.0
                a = a21[r:r + 2048][v_]
                o0, n_ = (r >> 1) * sh[1] * K, (v_.shape[0] >> 1) * sh[1] * K
                mass[o0:o0 + n_] += np.bincount(ci * K + pos[id0[r:r + 2048][v_]], weights=a * w, minlength=n_)
                mass[o0:o0 + n_] += np.bincount(ci * K + pos[id1[r:r + 2048][v_]], weights=a * (1.0 - w), minlength=n_)
            mass = mass.reshape(sh[0], sh[1], K)
        else:
            mass = mass.reshape(sh[0], 2, sh[1], 2, len(ids)).sum(axis=(1, 3))
        # cover: area-weighted mean of the valid children, round half up
        aw = area * val
        num = (cov * aw[..., None]).reshape(sh[0], 2, sh[1], 2, 8).sum(axis=(1, 3))
        den = aw.reshape(sh[0], 2, sh[1], 2).sum(axis=(1, 3))
        v = den > 0
        c = np.floor(num / np.where(v, den, 1.0)[..., None] + 0.5)
        c = np.where(v[..., None], c, 0).astype(np.uint16)
        k0 = np.argmax(mass, axis=2)  # ties: first position = lower id (ids ascending)
        m0 = np.take_along_axis(mass, k0[..., None], 2)[..., 0]
        np.put_along_axis(mass, k0[..., None], -1.0, 2)
        k1 = np.argmax(mass, axis=2)
        m1 = np.maximum(np.take_along_axis(mass, k1[..., None], 2)[..., 0], 0.0)
        np.put_along_axis(mass, k0[..., None], m0[..., None], 2)
        s0, s1 = ids[k0], np.where(m1 > 0, ids[k1], ids[k0])
        ww = np.where(m1 > 0, np.rint(255.0 * m0 / np.maximum(m0 + m1, 1e-300)), 255).astype(np.int64)
        ww = np.maximum(ww, 128)
        s1 = np.where(ww == 255, s0, s1)  # canonical: a pure cell names one community
        s0 = np.where(v, s0, NODATA)
        s1 = np.where(v, s1, NODATA)
        ww = np.where(v, ww, 0)
        o = (i0 >> (LEAF - L), j0 >> (LEAF - L))
        levels[L] = {"state": pack_state(s0, s1, ww), "cover": c, "valid": v, "origin": o}
        cov, val = c.astype(np.float64), v
        area = area_grid(L, o[0], o[1], sh[1], sh[0])
        log(f"pyramid level {L}: {int(v.sum())} cells with data")
    return levels


def write_pages(path, level, arr, valid, origin, words, fill, crop=None):
    """arr: (nj, ni) u32 or (nj, ni, words) u32. Pages with at least one valid cell."""
    i0, j0 = origin
    nj, ni = valid.shape
    pi0, pj0 = i0 // PAGE, j0 // PAGE
    pi1, pj1 = (i0 + ni - 1) // PAGE, (j0 + nj - 1) // PAGE
    keys, chunks = [], []
    for pj in range(pj0, pj1 + 1):
        for pi in range(pi0, pi1 + 1):
            if crop is not None:
                (ci0, cj0, ci1, cj1) = crop
                if pi * PAGE >= ci1 or (pi + 1) * PAGE <= ci0 or pj * PAGE >= cj1 or (pj + 1) * PAGE <= cj0:
                    continue
            page = np.full((PAGE, PAGE, words), fill, np.uint32)
            a0, b0 = pi * PAGE - i0, pj * PAGE - j0
            sa, sb = max(a0, 0), max(b0, 0)
            ea, eb = min(a0 + PAGE, ni), min(b0 + PAGE, nj)
            if ea <= sa or eb <= sb or not valid[sb:eb, sa:ea].any():
                continue
            src = arr[sb:eb, sa:ea].reshape(eb - sb, ea - sa, words)
            page[sb - b0:eb - b0, sa - a0:ea - a0] = src
            keys.append((FACE, pi, pj))
            chunks.append(page.astype("<u4").tobytes())
    order = sorted(range(len(keys)), key=lambda k: keys[k])
    with open(path, "wb") as f:
        f.write(b"STWEPG01")
        f.write(struct.pack("<IIII", level, len(keys), PAGE, words))
        for k in order:
            f.write(struct.pack("<III", *keys[k]))
        for k in order:
            f.write(chunks[k])
    h = hashlib.sha256(open(path, "rb").read()).hexdigest()
    return {"level": level, "file": path.name, "pages": len(keys), "bytes": path.stat().st_size, "sha256": h}


def cover_words(c):
    c = c.astype(np.uint32)
    return np.stack([c[..., 2 * k] | (c[..., 2 * k + 1] << 16) for k in range(4)], axis=-1)


def write_all(levels, outdir, crop21=None):
    outdir.mkdir(parents=True, exist_ok=True)
    files = []
    for L, d in sorted(levels.items()):
        crop = None
        if crop21 is not None:
            s = LEAF - L
            crop = (crop21[0] >> s, crop21[1] >> s, -(-crop21[2] >> s), -(-crop21[3] >> s))
        nod = NODATA | (NODATA << 10)
        files.append({"kind": "state", **write_pages(outdir / f"S{L:02d}.pages", L, d["state"], d["valid"], d["origin"], 1, nod, crop)})
        if L < LEAF:
            files.append({"kind": "cover", **write_pages(outdir / f"C{L:02d}.pages", L, cover_words(d["cover"]), d["valid"], d["origin"], 4, 0, crop)})
    return files


# ---------------------------------------------------------------- main


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--lam", type=float, default=None, help="skip tuning, use this lambda")
    ap.add_argument("--sigma", type=float, default=None)
    ap.add_argument("--pick", choices=["best", "terrain"], default="best",
                    help="config written as pages: best by validation, or the best terrain-conditioned one")
    args = ap.parse_args()
    t0 = time.time()
    G = grid_extent()
    i0, j0, ni, nj = G
    log(f"leaf grid face {FACE} level {LEAF}: i {i0}..{i0 + ni}, j {j0}..{j0 + nj} ({ni} x {nj} = {ni * nj / 1e6:.0f} M cells)")
    ll = cached("latlon", lambda: np.stack(latlon_grid(G)))
    lat, lon = ll[0], ll[1]
    cls30, tr, crs = load_bps()
    pc = cached("pixcoords", lambda: np.stack(pixel_coords(lat, lon, tr, crs)))
    col, row = pc[0], pc[1]
    H, W = cls30.shape
    pr, pcl = np.rint(row).astype(np.int64), np.rint(col).astype(np.int64)
    inbox = (lat >= AOI[1]) & (lat <= AOI[3]) & (lon >= AOI[0]) & (lon <= AOI[2])
    inr = (pr >= 0) & (pr < H) & (pcl >= 0) & (pcl < W)
    pix = np.where(inr, np.clip(pr, 0, H - 1) * W + np.clip(pcl, 0, W - 1), 0)
    valid = inbox & inr & (cls30.ravel()[pix] != NODATA)
    log(f"valid leaves {int(valid.sum()) / 1e6:.1f} M")
    hw = cached("heights", lambda: np.stack(heights(G, lat, lon)))
    h, lidar_w = hw[0], hw[1]
    z = cached("predictors", lambda: predictors(G, lat, lon, np.asarray(h)))
    log("predictors ready", z.shape)

    # 30 m aggregates (mean of the leaves whose centre falls in the pixel)
    npix = H * W
    pv = pix[valid]
    cnt = np.bincount(pv, minlength=npix).astype(np.float64)
    z30 = np.full((z.shape[0], H, W), np.nan, np.float32)
    for k in range(z.shape[0]):
        s = np.bincount(pv, weights=np.asarray(z[k])[valid], minlength=npix)
        z30[k] = np.where(cnt > 0, s / np.maximum(cnt, 1), np.nan).reshape(H, W)
    ho30 = tiles_heldout((H, W))
    train30 = ~ho30 & (cnt.reshape(H, W) >= 40)
    LL, edges = fit_niche(z30, cls30, train30)
    log(f"niche fitted on {int((train30 & (cls30 != NODATA)).sum())} training pixels")

    metrics = {"task": "ecology-0005", "grid": {"face": FACE, "level": LEAF, "i0": i0, "j0": j0, "ni": ni, "nj": nj},
               "valid_leaves": int(valid.sum()), "lidar_leaves": int((np.asarray(lidar_w) > 0).sum()),
               "predictors": PRED_NAMES, "nbins": NBINS, "tile_px": TILE, "heldout_rule": "sha256('ecology-0005 tile r c') % 10 < 3"}

    # speckle: valid pixels with no 4-neighbour of the same class (boundaries that no smooth
    # terrain model can place)
    vm = (cls30 != NODATA) & (cnt.reshape(H, W) >= 40)
    pad = np.pad(cls30, 1, constant_values=NODATA)
    same4 = np.zeros((H, W), bool)
    for dy, dx in ((-1, 0), (1, 0), (0, -1), (0, 1)):
        same4 |= pad[1 + dy:1 + dy + H, 1 + dx:1 + dx + W] == cls30
    metrics["bps_singleton_pixel_share"] = float((~same4 & vm).sum() / vm.sum())
    log("BpS singleton pixels (no 4-neighbour of the same class):", metrics["bps_singleton_pixel_share"])

    # ---- scale-transfer experiment: 90 m -> 30 m, with 30 m predictors
    coarse = mode3(cls30)
    rr, cc = np.mgrid[0:H, 0:W].astype(np.float32)
    cf, rf = (cc - 1.0) / 3.0, (rr - 1.0) / 3.0
    ok30 = (cls30 != NODATA) & (cnt.reshape(H, W) >= 40) & (rr < coarse.shape[0] * 3) & (cc < coarse.shape[1] * 3)
    ok30 &= np.isfinite(z30).all(axis=0)
    bins30 = binned(np.nan_to_num(z30), edges)
    # boundary pixels: the 3 x 3 coarse neighbourhood holds more than one class
    cpad = np.pad(coarse, 1, mode="edge")
    mixed = np.zeros(coarse.shape, bool)
    for dy in (-1, 0, 1):
        for dx in (-1, 0, 1):
            mixed |= cpad[1 + dy:1 + dy + coarse.shape[0], 1 + dx:1 + dx + coarse.shape[1]] != coarse
    mixed30 = np.zeros((H, W), bool)
    mixed30[:coarse.shape[0] * 3, :coarse.shape[1] * 3] = np.kron(mixed, np.ones((3, 3), bool))
    block = np.full((H, W), NODATA, np.int32)
    block[:coarse.shape[0] * 3, :coarse.shape[1] * 3] = np.kron(coarse, np.ones((3, 3), np.int32))
    sel = {"train": ok30 & ~ho30, "heldout": ok30 & ho30}
    exp = []
    base = {s: float((block[m] == cls30[m]).mean()) for s, m in sel.items()}
    base_b = {s: float((block[m & mixed30] == cls30[m & mixed30]).mean()) for s, m in sel.items()}
    exp.append({"lam": None, "sigma": None, "name": "block copy (nearest 90 m)", "acc": base, "acc_boundary": base_b})
    log("90->30 block copy", base, base_b)
    # range-term units: each feature is divided by its RMS fine-minus-coarse difference at
    # that scale (90 m -> 30 m here, 30 m -> level 21 below), so tau means the same thing at
    # both scales (terrain-0007: the Wasatch spectrum is one power law from 1 m to 256 m)
    tm = train30 & np.isfinite(z30).all(axis=0)
    z30n = np.nan_to_num(z30).astype(np.float32)
    Hc, Wc = coarse.shape
    z90 = z30n[:, :Hc * 3, :Wc * 3].reshape(z30n.shape[0], Hc, 3, Wc, 3).mean(axis=(2, 4))
    z90up = np.zeros_like(z30n)
    z90up[:, :Hc * 3, :Wc * 3] = np.kron(z90, np.ones((1, 3, 3), np.float32))
    tm3 = tm.copy()
    tm3[Hc * 3:, :] = False
    tm3[:, Wc * 3:] = False
    sc90 = np.array([float(np.sqrt(np.mean((z30n[k] - z90up[k])[tm3] ** 2))) for k in range(z30n.shape[0])])
    sv = np.flatnonzero(valid.ravel())
    sv = sv[::max(1, len(sv) // 2_000_000)]
    sc21 = np.array([float(np.sqrt(np.mean((np.asarray(z[k]).ravel()[sv] - z30n[k].ravel()[pix.ravel()[sv]]) ** 2)))
                     for k in range(z.shape[0])])
    log("range scales 90->30", sc90.round(3), "30->level 21", sc21.round(3))
    z30s = z30n / sc90[:, None, None]
    z90s = z90 / sc90[:, None, None]
    rng = np.random.default_rng(5)
    sub = {}
    for s_, m in sel.items():
        idx = np.flatnonzero(m & mixed30)
        sub[s_] = np.sort(rng.choice(idx, size=min(600_000, len(idx)), replace=False))
    FEATS = {"none": (), "elev": (0,), "elev+hli": (0, 1), "elev+hli+tpi300+twi": (0, 1, 3, 4), "all": (0, 1, 2, 3, 4)}
    configs = []
    for sg in ([args.sigma] if args.sigma is not None else [0.5, 0.7, 1.0]):
        for lam in ([args.lam] if args.lam is not None else [0.0, 0.2]):
            configs.append({"sigma": sg, "lam": lam, "tau": None, "feats": "none"})
            for tau in [0.5, 1.0, 2.0, 4.0]:
                for fname in ["elev", "elev+hli", "elev+hli+tpi300+twi", "all"]:
                    configs.append({"sigma": sg, "lam": lam, "tau": tau, "feats": fname})

    def run90(cfg, idx):
        f = FEATS[cfg["feats"]]
        r_, c_ = np.unravel_index(idx, (H, W))
        zf = z30s[list(f)][:, r_, c_] if f else None
        zc = z90s[list(f)] if f else None
        a, _, _ = downscale(cf.ravel()[idx], rf.ravel()[idx], coarse, bins30.reshape(bins30.shape[0], -1)[:, idx], LL,
                            cfg["lam"], cfg["sigma"], zf, zc, cfg["tau"] if f else None)
        return float((a == cls30.ravel()[idx]).mean())

    for cfg in configs:
        cfg["acc_boundary"] = {s_: run90(cfg, sub[s_]) for s_ in sub}
        exp.append(cfg)
        log("90->30", cfg)
    tuned = [e for e in exp if "feats" in e]
    best = max(tuned, key=lambda e: e["acc_boundary"]["train"])
    prior_only = max((e for e in tuned if e["lam"] == 0.0 and e["feats"] == "none"), key=lambda e: e["acc_boundary"]["train"])
    for e in (best, prior_only):
        e["acc_heldout_all"] = run90(e, np.flatnonzero(sel["heldout"]))
    metrics["scale_transfer_90_to_30"] = exp
    metrics["range_scale_90_to_30"], metrics["range_scale_30_to_21"] = sc90.tolist(), sc21.tolist()
    metrics["chosen"] = {k: best[k] for k in ("lam", "sigma", "tau", "feats")}
    metrics["chosen"]["by"] = "max training boundary accuracy, 90 m -> 30 m (600k boundary pixels)"
    log("chosen", best, "prior only", prior_only)

    # ---- apply at level 21
    zb = cached("bins", lambda: binned(np.nan_to_num(np.asarray(z)), edges))
    best_terrain = max((e for e in tuned if e["feats"] != "none" or e["lam"] > 0), key=lambda e: e["acc_boundary"]["train"])
    pick = best if args.pick == "best" else best_terrain
    metrics["picked"] = args.pick
    runs = [pick]
    for e in (best, prior_only, best_terrain):
        if all(e is not r for r in runs):
            runs.append(e)
    metrics["best_terrain_config"] = {k: best_terrain[k] for k in ("lam", "sigma", "tau", "feats", "acc_boundary")}
    results = {}
    for cfg in runs:
        f = FEATS[cfg["feats"]]
        id0, id1, w0 = score_leaves(np.asarray(col), np.asarray(row), zb, cls30, LL, cfg["lam"], cfg["sigma"], valid,
                                    tau=cfg["tau"] if f else None, feats=f, z=z, z30s=z30n / sc21[:, None, None], sc=sc21)
        res, dom = agreement(id0, id1, w0, pix, cls30, ho30, valid)
        name = f"lam{cfg['lam']}_sigma{cfg['sigma']}_tau{cfg['tau']}_{cfg['feats']}"
        results[name] = res
        log(f"level 21 {name}:", res)
        if cfg is pick:
            keep = (id0, id1, w0, dom)
            metrics["ecology/bps_agreement_30m"] = res["heldout"]
    metrics["level21"] = results
    id0, id1, w0, dom = keep

    # ---- pyramid and pages
    levels = pyramid(id0, id1, w0, G)
    files = write_all(levels, OUT)
    lid = np.argwhere(np.asarray(lidar_w) > 0)
    crop = (i0 + int(lid[:, 1].min()), j0 + int(lid[:, 0].min()), i0 + int(lid[:, 1].max()) + 1, j0 + int(lid[:, 0].max()) + 1)
    dive_files = write_all(levels, OUT / "dive", crop21=crop)
    metrics["dive_crop_level21"] = crop

    # ---- round-trip samples for the Rust reader
    rng = np.random.default_rng(20261211)
    samples = []
    for L, d in sorted(levels.items()):
        vv = np.argwhere(d["valid"])
        if crop is not None:
            s = LEAF - L
            o = d["origin"]
            inside = ((vv[:, 1] + o[0]) >= (crop[0] >> s)) & ((vv[:, 1] + o[0]) < (crop[2] >> s)) & \
                     ((vv[:, 0] + o[1]) >= (crop[1] >> s)) & ((vv[:, 0] + o[1]) < (crop[3] >> s))
            vv = vv[inside]
        pick = vv[rng.choice(len(vv), size=min(2000, len(vv)), replace=False)]
        for (r, c) in pick:
            samples.append({"level": L, "i": int(c + d["origin"][0]), "j": int(r + d["origin"][1]),
                            "state": int(d["state"][r, c]), "cover": [int(x) for x in d["cover"][r, c]]})
    json.dump({"face": FACE, "samples": samples}, open(OUT / "samples.json", "w"))
    json.dump({"face": FACE, "samples": samples}, open(OUT / "dive" / "samples.json", "w"))

    # ---- 30 m maps for figures (dominant aggregate and BpS), small
    np.save(OUT / "dominant30.npy", dom.astype(np.int16))
    np.save(OUT / "bps30.npy", cls30.astype(np.int16))
    np.save(OUT / "heldout30.npy", ho30)
    metrics["edges"] = edges.tolist()
    metrics["seconds"] = round(time.time() - t0, 1)
    metrics["version"] = VERSION
    metrics["cls30_source"] = CLS30 or "aoi/bps.tif (LANDFIRE BpS)"
    index = {"format": "stw-ecology-pages/1", "page_cells": PAGE, "face": FACE, "leaf_level": LEAF,
             "state_word": "id0 | id1 << 10 | w0 << 20; 1022 water, 1023 no data",
             "cover_words": "4 x u32, word k = stratum 2k | stratum 2k+1 << 16 (Q16)",
             "community_table": "layers/ecology/data/community_ids.csv", "files": files, "metrics": metrics}
    json.dump(index, open(OUT / "index.json", "w"), indent=1)
    json.dump({**index, "files": dive_files, "crop_level21": list(crop)}, open(OUT / "dive" / "index.json", "w"), indent=1)
    json.dump(metrics, open(OUT / "metrics.json", "w"), indent=1)
    log("done", round(time.time() - t0), "s; bps_agreement_30m (held out)", metrics["ecology/bps_agreement_30m"])


if __name__ == "__main__":
    main()
