"""terrain-0013: un-human the valley-floor lidar (Natural Present).

The 3DEP 1 m bare earth under the Salt Lake Valley keeps human grading: house pads,
street cuts and curbs, freeway and rail embankments, canals, sculpted parks. This tool
turns a set of 1 m bare-earth tiles into a natural surface on the same grid:

    N = L + w * (target - L),  target = T + X (min(L, T + X) in creek corridors)

- L: the measured bare earth (NAVD88 metres, as in the source GeoTIFF).
- T: the natural trend, a robust low-pass of L: 8 m block medians, a 152 m median
  filter, then a Gaussian (sigma 48 m), cubic back to 1 m. Pads, streets and
  embankments are narrower than the median window, so the trend is the yard level the
  grading was cut from and filled to; wavelengths above about 300 m (the alluvial fans,
  the lake terraces) stay measured.
- X: generated micro-relief for the band the trend removed (1 to 256 m), octave RMS
  from the measured natural valley floor (research 05, "RMS height per octave",
  valley floor row). Value noise on a global UTM lattice from an integer hash, so it is
  seamless across tiles and the same on every run (determinism rule: a pure function
  of position and SEED).
- w: where to replace. w = graded * gentle.
  graded: the detector. Natural ground at this slope has 2 to 16 m band RMS of about
    0.03 m (valley floor) to 0.1 m (alluvial fan); grading puts sharp steps of 0.15 to
    several metres into it. A 1 m post is graded when the local band RMS (48 m window)
    exceeds BAND_RMS_HUMAN, or when |L - T| exceeds STEP_HUMAN (embankments, pads,
    cuts wider than the band); the mask is dilated and feathered (sigma 16 m).
  keep: natural creek corridors, from OpenStreetMap named open channels
    (waterway = river or stream, not tunnel/culvert; ODbL): 1 within KEEP_IN m of the
    line, falling to 0 at KEEP_OUT m. There the target is min(L, T + X): the measured
    channel below the natural surface stays (Mill Creek, Parleys Creek, the Jordan
    River), anything built above it goes. Culverted reaches get no channel (none in the
    lidar to keep; a known limitation), and ponds dug inside a corridor stay.
  ravines: natural incisions OSM does not name are kept the same way: areas more than
    2 m below the trend, larger than 0.5 ha, elongated (major / minor axis > 3; pits
    and basins are compact), and not within 25 m of an OSM railway or motorway (cuts).
  gentle: 1 where the regional slope (trend smoothed with sigma GENTLE_R, 300 m) is
    below 6 degrees and the regional height below 1,600 m; 0 above 8 degrees or
    1,650 m (valley floor and the developed benches; mountains, canyon floors,
    moraines and ridge tops are never replaced).

Neighbouring tiles in the same run supply a HALO, so T and w agree across tile seams.

v2 (lead review 2026-12-12: natural benches, Bonneville and Provo shoreline scarps,
stream terraces and banks must survive; fill plausible for a fan; pages change only in
the disc):
- landform keep: T follows the measured surface at landform scale, Ls (Gaussian
  LS_SIGMA), where |Ls - T| exceeds human grading (from 0 at KEEP_LO to all at KEEP_HI):
  terrace risers, shoreline scarps and ravine walls stay; pads and streets (under KEEP_LO)
  go. Not within HUMAN_LINE_R of an OSM railway or motorway (embankments and cuts).
- natural cover: w = 0 on NLCD 2021 natural classes (NATURAL_LC), feathered NAT_FEATHER:
  the detector's band RMS also fires on natural rough ground (v1 replaced 18% of the
  natural shoreline benches on x43y451, unhuman_check.py).
- disc: w tapers to 0 between DISC[0] and DISC[1] of --stand (`--disc none` for the
  whole tile, used only to test the detector).
- roughness: research 05's valley-floor and alluvial-fan octave rows, blended by the
  regional slope (FAN_SLOPE). Measuring it from "natural" ground near the valley was
  tried and dropped: NLCD shrub and grassland under 1,450 m within 10 km is laser-levelled
  fields, a landfill and fill dumps (layers/terrain/experiments.jsonl, 2026-12-12).
- landform keep only for elongated residuals (landform_shape): compact ones are
  detention basins, pits and stockpiles.

Usage: /data/stw/.venv/bin/python -I unhuman_floor.py SRC.tif [SRC.tif ...] --out DIR
         [--halo NEIGHBOUR.tif ...] [--stand LAT,LON] [--crop E0,N0,E1,N1]
Writes DIR/<name>_natural.tif (float32, NAVD88, same grid and nodata as the source),
DIR/<name>_w.tif (u8, 255 * w) and DIR/metrics.json (graded fraction before and after,
height change statistics, the same within 2 km of --stand).
"""
import argparse
import json
import os
import time
from pathlib import Path

import numpy as np
import rasterio
from pyproj import Transformer
from scipy import ndimage

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
OSM = STW / "raw/osm_waterways/slc_waterways_2026-12-11.json"
OSM_HUMAN = STW / "raw/osm_waterways/slc_rail_motorway_2026-12-11.json"
SEED = 20261211
HALO = 1024  # m, multiple of BLOCK (3 x GENTLE_R plus the median)
BLOCK = 8  # m, trend block median
MED_CELLS = 19  # 152 m median window at BLOCK spacing
TREND_SIGMA = 6.0  # cells (48 m; 24 m left the 200 m street blocks as faint ribs)
BAND_LO, BAND_WIN = 8.0, 24.0  # high-pass sigma (m) and RMS window sigma (m)
BAND_RMS_HUMAN = 0.06  # m
STEP_HUMAN = 0.5  # m
FEATHER = 16.0  # m
KEEP_IN, KEEP_OUT = 30.0, 80.0  # m
SLOPE_IN, SLOPE_OUT = 6.0, 8.0  # degrees
RAVINE_DEPTH = 2.0  # m below the trend
RAVINE_AREA = 5000.0  # m^2
RAVINE_ELONG = 3.0  # major / minor axis
RAVINE_HUMAN_R = 100.0  # m: a ravine this close to a railway, motorway or canal is a cut (25 and 60 m left the canal cut by the standpoint)
GENTLE_R = 300  # m: Gaussian sigma of the regional slope the gate reads
# v2 (lead review 2026-12-12: natural benches, shoreline scarps and stream banks must survive)
LS_SIGMA = 8.0  # m: the measured surface at landform scale (pads and streets are below tau)
KEEP_LO, KEEP_HI = 1.5, 3.0  # m: |Ls - T| kept from 0 at KEEP_LO to all at KEEP_HI
HUMAN_LINE_R, HUMAN_LINE_FEATHER = 100.0, 20.0  # m: no landform keep near railways, motorways and canals (60 m left the canal cut by the standpoint, mapped 70 m off)
NLCD = STW / "raw/ecology/nlcd/nlcd2021_aoi.tif"
NATURAL_LC = (41, 42, 43, 52, 71, 90, 95)  # NLCD 2021 forest, shrub, grassland, wetlands
NAT_FEATHER = 16.0  # m
STRAIGHT_STD_M, STRAIGHT_BEND_M = 35.0, 3.0  # longer than about 120 m (major-axis std) and
# bending less than this (RMS parabola minus line): ruler-straight, a cut or embankment
DISC = (1750.0, 2000.0)  # m: replace only within DISC[0] of --stand, blend to measured at DISC[1]
ELEV_IN, ELEV_OUT = 1600.0, 1650.0  # m NAVD88: valley floor and the developed benches
# research 05, RMS per octave [lam/2, lam] for lam = 2 .. 256 m, valley floor (Utah Lake
# margin flats, < 2 deg) and alluvial fan (2 to 8 deg). The fill blends them by the
# regional slope, FAN_SLOPE (lead review, condition 1: natural roughness, not a blur;
# v1 used the valley-floor row alone and left 97% of the 2 km disc within 2 cm of a plane
# on 8 m blocks, against 22% for the graded city).
OCTAVES = [(2, 0.010), (4, 0.011), (8, 0.013), (16, 0.019), (32, 0.031), (64, 0.052), (128, 0.070), (256, 0.100)]
OCTAVES_FAN = [(2, 0.013), (4, 0.020), (8, 0.046), (16, 0.093), (32, 0.18), (64, 0.32), (128, 0.45), (256, 0.93)]
FAN_SLOPE = (0.5, 2.0)  # deg: valley-floor row (research 05's samples are Utah Lake margin
# flats, lake plain) at or below, fan row (its class starts at 2 deg) at or above; the
# disc is the distal Mill Creek and Parleys fan at about 1 deg


# ---------------------------------------------------------------- deterministic noise
def _hash(ix, iy, k):
    """splitmix64 of (ix, iy, k, SEED): uint64, the same on every machine."""
    with np.errstate(over="ignore"):
        x = (ix.astype(np.uint64) * np.uint64(0x9E3779B97F4A7C15)) ^ (iy.astype(np.uint64) * np.uint64(0xC2B2AE3D27D4EB4F))
        x ^= np.uint64((k * 0x165667B19E3779F9 + SEED) & 0xFFFFFFFFFFFFFFFF)
        x = (x ^ (x >> np.uint64(30))) * np.uint64(0xBF58476D1CE4E5B9)
        x = (x ^ (x >> np.uint64(27))) * np.uint64(0x94D049BB133111EB)
        return x ^ (x >> np.uint64(31))


def _gauss(ix, iy, k):
    h1, h2 = _hash(ix, iy, 2 * k), _hash(ix, iy, 2 * k + 1)
    u1 = ((h1 >> np.uint64(11)).astype(np.float64) + 0.5) / 2.0**53
    u2 = (h2 >> np.uint64(11)).astype(np.float64) / 2.0**53
    return np.sqrt(-2.0 * np.log(u1)) * np.cos(2.0 * np.pi * u2)


def _bspline_w(t):
    """Cubic B-spline weights for the 4 lattice points around fractional position t."""
    return np.stack([(1 - t) ** 3 / 6, (3 * t**3 - 6 * t**2 + 4) / 6, (-3 * t**3 + 3 * t**2 + 3 * t + 1) / 6, t**3 / 6])


# variance of a cubic B-spline of unit iid lattice values, averaged over a cell
_t = (np.arange(64) + 0.5) / 64
_BVAR = float((_bspline_w(_t) ** 2).sum(0).mean() ** 2)


def micro_relief(e0, n0, ny, nx, octaves=OCTAVES, mix=None, octaves2=OCTAVES_FAN):
    """Sum of octaves on post centres e0 + c + 0.5, n0 - r - 0.5 (UTM metres).
    Octave k: B-spline value noise on a lattice of spacing lam / 2, scaled to its RMS;
    with `mix` (per post, 0..1) the RMS is interpolated from `octaves` to `octaves2`."""
    out = np.zeros((ny, nx), np.float32)
    xe = e0 + np.arange(nx) + 0.5
    yn = n0 - np.arange(ny) - 0.5
    for k, (lam, rms) in enumerate(octaves):
        s = lam / 2.0
        fx, fy = xe / s, yn / s
        x0, y0 = np.floor(fx).astype(np.int64), np.floor(fy).astype(np.int64)
        wx, wy = _bspline_w(fx - x0), _bspline_w(fy - y0)
        lx = np.arange(x0.min() - 1, x0.max() + 3)
        ly = np.arange(y0.min() - 1, y0.max() + 3)
        LX, LY = np.meshgrid(lx, ly)
        lat = _gauss(LX + (1 << 40), LY + (1 << 40), k).astype(np.float32)
        # along x, then y (separable)
        cx = x0 - lx[0]
        A = sum(wx[q].astype(np.float32)[None, :] * lat[:, cx - 1 + q] for q in range(4))
        cy = y0 - ly[0]
        B = sum(wy[q].astype(np.float32)[:, None] * A[cy - 1 + q, :] for q in range(4))
        if mix is None:
            out += (rms / np.sqrt(_BVAR)) * B
        else:
            out += ((rms + mix * (octaves2[k][1] - rms)) / np.sqrt(_BVAR)) * B
    return out


# ---------------------------------------------------------------- pieces
def block_nanmedian(a, b):
    ny, nx = a.shape[0] // b, a.shape[1] // b
    v = a[: ny * b, : nx * b].reshape(ny, b, nx, b).transpose(0, 2, 1, 3).reshape(ny, nx, b * b)
    with np.errstate(all="ignore"):
        import warnings
        with warnings.catch_warnings():
            warnings.simplefilter("ignore", RuntimeWarning)
            return np.nanmedian(v, axis=2)


def fill_nearest(a):
    bad = ~np.isfinite(a)
    if not bad.any():
        return a
    idx = ndimage.distance_transform_edt(bad, return_distances=False, return_indices=True)
    return a[tuple(idx)]


def trend(L):
    m = block_nanmedian(L, BLOCK)
    valid = np.isfinite(m)
    m = fill_nearest(m)
    m = ndimage.median_filter(m, size=MED_CELLS, mode="nearest")
    m = ndimage.gaussian_filter(m, TREND_SIGMA, mode="nearest")
    # back to 1 m: cubic, post centres at block centres
    ny, nx = L.shape
    r = (np.arange(ny) + 0.5) / BLOCK - 0.5
    c = (np.arange(nx) + 0.5) / BLOCK - 0.5
    coef = ndimage.spline_filter(m, order=3)
    T = np.empty((ny, nx), np.float32)
    for i0 in range(0, ny, 1024):
        rr = r[i0:i0 + 1024]
        R, C = np.meshgrid(rr, c, indexing="ij")
        T[i0:i0 + 1024] = ndimage.map_coordinates(coef, [R, C], order=3, prefilter=False, mode="nearest")
    return T, valid


def graded_mask(L, T):
    """1 where the surface is human-graded (before feathering), and the band RMS."""
    Lf = fill_nearest(L).astype(np.float32)
    band = Lf - ndimage.gaussian_filter(Lf, BAND_LO)
    rms = np.sqrt(ndimage.gaussian_filter(band * band, BAND_WIN))
    return (rms > BAND_RMS_HUMAN) | (np.abs(Lf - T) > STEP_HUMAN), rms


def rasterize_lines(path, want, e0, n0, ny, nx, pad):
    """Posts hit by the OSM ways of `path` for which want(tags) is true; and their names."""
    d = json.loads(Path(path).read_text())
    to_utm = Transformer.from_crs("EPSG:4326", "EPSG:26912", always_xy=True)
    hit = np.zeros((ny, nx), bool)
    names = set()
    for el in d["elements"]:
        tg = el.get("tags", {})
        if not want(tg):
            continue
        g = el.get("geometry") or []
        if len(g) < 2:
            continue
        E, N = to_utm.transform([p["lon"] for p in g], [p["lat"] for p in g])
        E, N = np.asarray(E), np.asarray(N)
        if E.max() < e0 - pad or E.min() > e0 + nx + pad or N.min() > n0 + pad or N.max() < n0 - ny - pad:
            continue
        names.add(tg.get("name") or tg.get("railway") or tg.get("highway"))
        for a in range(len(E) - 1):
            n = int(max(abs(E[a + 1] - E[a]), abs(N[a + 1] - N[a])) / 0.5) + 2
            ee = np.linspace(E[a], E[a + 1], n)
            nn = np.linspace(N[a], N[a + 1], n)
            c = np.floor(ee - e0).astype(int)
            r = np.floor(n0 - nn).astype(int)
            ok = (r >= 0) & (r < ny) & (c >= 0) & (c < nx)
            hit[r[ok], c[ok]] = True
    return hit, sorted(n for n in names if n)


def human_lines(e0, n0, ny, nx, pad):
    """Posts on OSM railways and motorways, and on canals, ditches and drains (open or
    culverted: the Jordan and Salt Lake City Canal runs in a 4 m cut 150 m south-east
    of the standpoint)."""
    a, _ = rasterize_lines(OSM_HUMAN, lambda tg: True, e0, n0, ny, nx, pad)
    b, _ = rasterize_lines(OSM, lambda tg: tg.get("waterway") in ("canal", "ditch", "drain"), e0, n0, ny, nx, pad)
    return a | b


def keep_corridors(e0, n0, ny, nx):
    """Distance-based keep weight from OSM named open river/stream lines."""
    hit, names = rasterize_lines(OSM, lambda tg: tg.get("waterway") in ("river", "stream") and tg.get("name") and not tg.get("tunnel"),
                                 e0, n0, ny, nx, KEEP_OUT)
    if not hit.any():
        return np.zeros((ny, nx), np.float32), names
    dist = ndimage.distance_transform_edt(~hit).astype(np.float32)
    return np.clip((KEEP_OUT - dist) / (KEEP_OUT - KEEP_IN), 0.0, 1.0), names


def natural_shape(yy, xx, cell):
    """Elongated (major / minor axis > RAVINE_ELONG: pits, basins and stockpiles are
    compact) and not long and ruler-straight (STRAIGHT_*: a cut or embankment OSM does not
    map, such as the abandoned rail cut 150 m south-east of the standpoint; natural risers,
    scarps and ravines of that length bend with the contours). Cells of `cell` m."""
    P = np.stack([yy, xx]).astype(float)
    ev, vec = np.linalg.eigh(np.cov(P) + 1e-6 * np.eye(2))
    el = np.sqrt(ev[1] / ev[0])
    if el <= RAVINE_ELONG:
        return False
    if np.sqrt(ev[1]) * cell <= STRAIGHT_STD_M:
        return True
    # bend: how far a parabola through the band departs from a straight line (m)
    Q = vec.T @ (P - P.mean(1, keepdims=True))
    t, v = Q[1], Q[0]
    quad = np.polyval(np.polyfit(t, v, 2), t) - np.polyval(np.polyfit(t, v, 1), t)
    return float(np.sqrt(np.mean(quad * quad))) * cell > STRAIGHT_BEND_M


def ravines(L, T, e0, n0):
    """Natural incisions OSM does not name: connected areas more than RAVINE_DEPTH below
    the trend, larger than RAVINE_AREA, elongated (major / minor axis > RAVINE_ELONG:
    gravel pits and detention basins are compact), not along a railway or motorway (cuts).
    On BLOCK / 2 m cells; returns a keep weight on the 1 m grid and the count kept."""
    b = BLOCK // 2
    ny, nx = L.shape
    Lb = block_nanmedian(L, b)
    Tb = T[b // 2::b, b // 2::b][:Lb.shape[0], :Lb.shape[1]]
    deep = np.isfinite(Lb) & (Tb - Lb > RAVINE_DEPTH)
    lab, n = ndimage.label(deep, structure=np.ones((3, 3)))
    if n == 0:
        return np.zeros((ny, nx), np.float32), 0
    human = human_lines(e0, n0, ny, nx, 0.0)
    human_b = ndimage.binary_dilation(human[b // 2::b, b // 2::b][:Lb.shape[0], :Lb.shape[1]], iterations=int(RAVINE_HUMAN_R / b))
    keep = np.zeros(n + 1, bool)
    touched = np.bincount(lab[human_b], minlength=n + 1) > 0
    for k, sl in enumerate(ndimage.find_objects(lab), start=1):
        m = lab[sl] == k
        area = m.sum() * b * b
        if area < RAVINE_AREA or touched[k]:
            continue
        yy, xx = np.nonzero(m)
        if natural_shape(yy, xx, b):
            keep[k] = True
    km = keep[lab]
    if not km.any():
        return np.zeros((ny, nx), np.float32), 0
    dist = ndimage.distance_transform_edt(~km).astype(np.float32) * b
    w = np.clip((40.0 - dist) / 25.0, 0.0, 1.0)
    w1 = np.repeat(np.repeat(w, b, 0), b, 1)
    out = np.zeros((ny, nx), np.float32)
    out[:w1.shape[0], :w1.shape[1]] = w1[:ny, :nx]
    return out, int(keep.sum())


def natural_cover(e0, n0, ny, nx, classes=NATURAL_LC):
    """Feathered weight of NLCD 2021 natural classes (NATURAL_LC) on the 1 m grid, and
    the unfeathered mask on BLOCK cells."""
    nb_y, nb_x = ny // BLOCK, nx // BLOCK
    E, N = np.meshgrid(e0 + (np.arange(nb_x) + 0.5) * BLOCK, n0 - (np.arange(nb_y) + 0.5) * BLOCK)
    t = Transformer.from_crs("EPSG:26912", "EPSG:5070", always_xy=True)
    x, y = t.transform(E.ravel(), N.ravel())
    with rasterio.open(NLCD) as s:
        r, c = rasterio.transform.rowcol(s.transform, x, y)
        r, c = np.asarray(r), np.asarray(c)
        a = s.read(1)
    ok = (r >= 0) & (r < a.shape[0]) & (c >= 0) & (c < a.shape[1])
    lc = np.zeros(r.shape, np.uint8)
    lc[ok] = a[r[ok], c[ok]]
    nat8 = np.isin(lc.reshape(E.shape), classes)
    g = np.clip(2.0 * ndimage.gaussian_filter(nat8.astype(np.float32), NAT_FEATHER / BLOCK), 0.0, 1.0)
    g1 = np.repeat(np.repeat(g, BLOCK, 0), BLOCK, 1)
    out = np.zeros((ny, nx), np.float32)
    out[:g1.shape[0], :g1.shape[1]] = g1
    return out, nat8


def landform_shape(R):
    """1 on the parts of |R| > KEEP_LO that are shaped like natural landforms: elongated
    (major / minor axis > RAVINE_ELONG; risers, scarps, ravine walls), 0 on compact ones
    (detention basins, pits, stockpiles, fills). On BLOCK / 2 cells, back to 1 m,
    feathered 8 m. Raised and lowered parts are labelled separately. Long ruler-straight
    parts are dropped too (STRAIGHT_*)."""
    b = BLOCK // 2
    ny, nx = R.shape
    Rb = R[b // 2::b, b // 2::b]
    keep = np.zeros(Rb.shape, bool)
    for m in (Rb > KEEP_LO, Rb < -KEEP_LO):
        lab, n = ndimage.label(m, structure=np.ones((3, 3)))
        for k, sl in enumerate(ndimage.find_objects(lab), start=1):
            mk = lab[sl] == k
            if mk.sum() < 4:
                continue
            yy, xx = np.nonzero(mk)
            if natural_shape(yy, xx, b):
                keep[sl] |= mk
    g = ndimage.gaussian_filter(ndimage.binary_dilation(keep, iterations=2).astype(np.float32), 8.0 / b)
    g1 = np.repeat(np.repeat(np.clip(2.0 * g, 0.0, 1.0), b, 0), b, 1)
    out = np.zeros((ny, nx), np.float32)
    out[:g1.shape[0], :g1.shape[1]] = g1[:ny, :nx]
    return out


def slope_deg(a):
    gy, gx = np.gradient(a)
    return np.degrees(np.arctan(np.hypot(gx, gy)))


def frac(mask, sel):
    n = int(sel.sum())
    return float(mask[sel].sum() / n) if n else None


def stats(d):
    d = d[np.isfinite(d)]
    if d.size == 0:
        return None
    return {"n": int(d.size), "mean": float(d.mean()), "rms": float(np.sqrt((d * d).mean())),
            "p5": float(np.percentile(d, 5)), "p95": float(np.percentile(d, 95)), "max_abs": float(np.abs(d).max())}


# ---------------------------------------------------------------- main
def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("src", nargs="+")
    ap.add_argument("--out", required=True)
    ap.add_argument("--stand", default="40.701214,-111.858794")
    ap.add_argument("--halo", nargs="*", default=[], help="tiles read only for the halo (not written)")
    ap.add_argument("--crop", default=None, help="E0,N0,E1,N1 (UTM 12N): process only this window (tests)")
    ap.add_argument("--disc", default=f"{DISC[0]},{DISC[1]}", help="R_IN,R_OUT (m) around --stand, or 'none'")
    a = ap.parse_args()
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    srcs = [rasterio.open(p) for p in a.src + a.halo]
    targets = srcs[:len(a.src)]
    for s in srcs:
        assert s.crs.to_epsg() == 26912 and s.transform.a == 1.0 and s.transform.e == -1.0, s.name
        assert abs(s.transform.c - round(s.transform.c)) < 1e-3 and abs(s.transform.f - round(s.transform.f)) < 1e-3, s.name
    to_utm = Transformer.from_crs("EPSG:4326", "EPSG:26912", always_xy=True)
    lat_s, lon_s = map(float, a.stand.split(","))
    se, sn = to_utm.transform(lon_s, lat_s)
    metrics = {"tool": "unhuman_floor.py", "seed": SEED, "params": {
        "block_m": BLOCK, "median_m": BLOCK * MED_CELLS, "trend_sigma_m": BLOCK * TREND_SIGMA, "band_rms_human_m": BAND_RMS_HUMAN,
        "step_human_m": STEP_HUMAN, "feather_m": FEATHER, "keep_m": [KEEP_IN, KEEP_OUT], "slope_deg": [SLOPE_IN, SLOPE_OUT], "gentle_r_m": GENTLE_R, "elev_m": [ELEV_IN, ELEV_OUT],
        "octaves": OCTAVES, "octaves_fan": OCTAVES_FAN, "fan_slope_deg": FAN_SLOPE, "ls_sigma_m": LS_SIGMA, "keep_m": [KEEP_LO, KEEP_HI], "human_line_m": [HUMAN_LINE_R, HUMAN_LINE_FEATHER],
        "natural_lc": NATURAL_LC, "nat_feather_m": NAT_FEATHER, "disc_m": a.disc}, "stand_utm": [se, sn], "tiles": {}}
    disc_r = None if a.disc == "none" else tuple(map(float, a.disc.split(",")))
    mpath = out / "metrics.json"
    if mpath.exists():
        metrics["tiles"] = json.loads(mpath.read_text()).get("tiles", {})
    for s in targets:
        t0 = time.time()
        e0t, n0t = round(s.transform.c), round(s.transform.f)
        ny_t, nx_t = s.shape
        if a.crop:
            ce0, cn0, ce1, cn1 = map(float, a.crop.split(","))
            c0 = int((ce0 - e0t) // BLOCK * BLOCK)
            r0 = int((n0t - cn1) // BLOCK * BLOCK)
            c1, r1 = int(np.ceil((ce1 - e0t) / BLOCK) * BLOCK), int(np.ceil((n0t - cn0) / BLOCK) * BLOCK)
            c0, r0, c1, r1 = max(c0, 0), max(r0, 0), min(c1, nx_t), min(r1, ny_t)
        else:
            c0, r0, c1, r1 = 0, 0, nx_t, ny_t
        # window with halo, in this tile's pixel grid; filled from every source that overlaps
        # window: the core plus HALO, on blocks aligned to multiples of BLOCK in UTM, so
        # every tile's trend uses the same blocks (tiles start at ...994 or ...000)
        we0 = (e0t + c0 - HALO) // BLOCK * BLOCK
        wn0 = -((-(n0t - r0 + HALO)) // BLOCK) * BLOCK
        nx = -((-(e0t + c1 + HALO - we0)) // BLOCK) * BLOCK
        ny = -((-(wn0 - (n0t - r1) + HALO)) // BLOCK) * BLOCK
        cx0, cy0 = e0t + c0 - we0, wn0 - (n0t - r0)
        L = np.full((ny, nx), np.nan, np.float32)
        for o in srcs:
            oe0, on0 = o.transform.c, o.transform.f
            cc0, rr0 = int(round(we0 - oe0)), int(round(on0 - wn0))
            win = rasterio.windows.Window(cc0, rr0, nx, ny).intersection(rasterio.windows.Window(0, 0, o.shape[1], o.shape[0])) \
                if not (cc0 >= o.shape[1] or rr0 >= o.shape[0] or cc0 + nx <= 0 or rr0 + ny <= 0) else None
            if win is None:
                continue
            z = o.read(1, window=win).astype(np.float32)
            z[z < -1e4] = np.nan
            dr, dc = int(win.row_off) - rr0, int(win.col_off) - cc0
            sub = L[dr:dr + z.shape[0], dc:dc + z.shape[1]]
            take = np.isfinite(z) & ~np.isfinite(sub)
            sub[take] = z[take]
        valid = np.isfinite(L)
        T0, _ = trend(L)
        # landform keep: the measured surface at landform scale (Ls) where it departs from
        # the low-pass trend by more than human grading does (terrace risers, shoreline
        # scarps, ravine walls: several metres; pads, streets: under KEEP_LO), except along
        # railways and motorways (embankments and cuts)
        human = human_lines(we0, wn0, ny, nx, HUMAN_LINE_R + HUMAN_LINE_FEATHER)
        dh = ndimage.distance_transform_edt(~human).astype(np.float32) if human.any() else np.full((ny, nx), 1e9, np.float32)
        del human
        not_line = np.clip((dh - HUMAN_LINE_R) / HUMAN_LINE_FEATHER, 0.0, 1.0)
        del dh
        Rl = ndimage.gaussian_filter(fill_nearest(L).astype(np.float32), LS_SIGMA) - T0
        T = T0 + not_line * landform_shape(Rl) * np.clip((np.abs(Rl) - KEEP_LO) / (KEEP_HI - KEEP_LO), 0.0, 1.0) * Rl
        landform_kept = float(np.mean(np.abs(T - T0) > 0.5))
        del Rl
        graded, band_rms = graded_mask(L, T)
        g = ndimage.gaussian_filter(ndimage.binary_dilation(graded, iterations=4).astype(np.float32), FEATHER)
        g = np.clip(2.0 * g, 0.0, 1.0)
        keep, names = keep_corridors(we0, wn0, ny, nx)
        rav, n_rav = ravines(L, T, we0, wn0)
        keep = np.maximum(keep, rav)
        # gentle: the regional slope (trend smoothed with sigma GENTLE_R), so canyon floors,
        # moraines and ridge tops between steep sides are never replaced (first run, local
        # slope: a 152 m median moved Big Cottonwood's canyon floor by up to 52 m), while
        # creek ravines 5 to 15 m deep in the valley floor do not stop the replacement
        # around them (second run, steepest slope within 200 m: half the view's
        # foreground stayed graded)
        T8 = T[BLOCK // 2::BLOCK, BLOCK // 2::BLOCK]
        # (third run, regional slope alone: glacial valley floors and moraines at the
        # canyon mouths were replaced, up to 72 m), and only below the benches the city
        # was built on (ELEV, NAVD88)
        Tr = ndimage.gaussian_filter(T8, GENTLE_R / BLOCK, mode="nearest")
        gy, gx = np.gradient(Tr, BLOCK)
        sl8 = np.degrees(np.arctan(np.hypot(gx, gy)))
        g8 = np.clip((SLOPE_OUT - sl8) / (SLOPE_OUT - SLOPE_IN), 0.0, 1.0) * np.clip((ELEV_OUT - Tr) / (ELEV_OUT - ELEV_IN), 0.0, 1.0)
        gentle = ndimage.zoom(g8, (ny / g8.shape[0], nx / g8.shape[1]), order=1, grid_mode=True, mode="nearest")[:ny, :nx]
        natw, _ = natural_cover(we0, wn0, ny, nx)
        w = (g * gentle * (1.0 - natw)).astype(np.float32)
        del not_line
        if disc_r is not None:
            dd = np.hypot(we0 + np.arange(nx)[None, :] + 0.5 - se, wn0 - np.arange(ny)[:, None] - 0.5 - sn)
            w *= np.clip((disc_r[1] - dd) / (disc_r[1] - disc_r[0]), 0.0, 1.0).astype(np.float32)
            del dd
        mix8 = np.clip((sl8 - FAN_SLOPE[0]) / (FAN_SLOPE[1] - FAN_SLOPE[0]), 0.0, 1.0)
        mix = ndimage.zoom(mix8, (ny / mix8.shape[0], nx / mix8.shape[1]), order=1, grid_mode=True, mode="nearest")[:ny, :nx]
        X = micro_relief(we0, wn0, ny, nx, mix=mix.astype(np.float32))
        fan_mix = float(np.mean(mix))
        del mix
        nat = T + X
        # in a creek corridor keep what is below the natural surface (the channel), drop
        # what was built above it (pads, embankments, bridges' fill)
        target = nat + keep * (np.fmin(L, nat) - nat)
        N = np.where(valid, L + w * (target - L), np.nan).astype(np.float32)
        # detector on the result (same thresholds): graded fraction after
        graded_after, band_after = graded_mask(N, T)
        core = (slice(cy0, cy0 + r1 - r0), slice(cx0, cx0 + c1 - c0))
        Nc, wc = N[core], w[core]
        name = Path(s.name).stem
        prof = dict(s.profile)
        prof.update(width=c1 - c0, height=r1 - r0, dtype="float32", nodata=-999999.0, compress="deflate", predictor=3,
                    tiled=True, blockxsize=512, blockysize=512, BIGTIFF="IF_SAFER",
                    transform=rasterio.Affine(1.0, 0.0, e0t + c0, 0.0, -1.0, n0t - r0))
        with rasterio.open(out / f"{name}_natural.tif", "w", **prof) as dst:
            dst.write(np.where(np.isfinite(Nc), Nc, -999999.0).astype(np.float32), 1)
        prof.update(dtype="uint8", nodata=None, predictor=1)
        with rasterio.open(out / f"{name}_w.tif", "w", **prof) as dst:
            dst.write(np.rint(255 * wc).astype(np.uint8), 1)
        # metrics: whole tile, and within 2 km of the standpoint; outside the keep corridors
        rr, cc = np.mgrid[0:r1 - r0, 0:c1 - c0]
        E = e0t + c0 + cc + 0.5
        Nn = n0t - r0 - rr - 0.5
        disc = np.hypot(E - se, Nn - sn) <= 2000.0
        vc = valid[core]
        out_keep = (keep[core] < 0.5) & vc & (gentle[core] > 0.5)
        dz = (Nc - L[core])[wc > 0.01]
        tm = {
            "window_px": [r0, c0, r1, c1], "seconds": None, "creeks_kept": names, "ravines_kept": n_rav,
            "valid_fraction": float(vc.mean()),
            "graded_fraction_before": frac(graded[core], out_keep), "graded_fraction_after": frac(graded_after[core], out_keep),
            "replaced_fraction_w_gt_0.5": frac(wc > 0.5, vc),
            "band_rms_2_16m_median_before": float(np.median(band_rms[core][out_keep])) if out_keep.any() else None,
            "band_rms_2_16m_median_after": float(np.median(band_after[core][out_keep])) if out_keep.any() else None,
            "dz_replaced_m": stats(dz),
            "landform_kept_fraction_gt_0.5m": landform_kept, "fan_mix_mean": fan_mix,
            "disc_2km": None,
        }
        if (disc & vc).any():
            dk = disc & out_keep
            tm["disc_2km"] = {
                "posts": int((disc & vc).sum()),
                "graded_fraction_before": frac(graded[core], dk), "graded_fraction_after": frac(graded_after[core], dk),
                "replaced_fraction_w_gt_0.5": frac(wc > 0.5, disc & vc),
                "dz_replaced_m": stats((Nc - L[core])[disc & (wc > 0.01)]),
            }
        tm["seconds"] = round(time.time() - t0, 1)
        metrics["tiles"][name] = tm
        print(name, json.dumps(tm), flush=True)
        if mpath.exists():  # other processes may run other tiles into the same dir
            metrics["tiles"] = {**json.loads(mpath.read_text()).get("tiles", {}), name: tm}
        mpath.write_text(json.dumps(metrics, indent=1))  # saved per tile
    print(f"done -> {out}")


if __name__ == "__main__":
    main()
