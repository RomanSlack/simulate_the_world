"""terrain-0013: false-positive check for unhuman_floor.py.

Natural landforms (Lake Bonneville shoreline benches, stream terraces and banks, fan
surfaces) must not be replaced. This reads the replacement weight w (DIR/<name>_w.tif)
next to the source lidar and NLCD 2021 land cover, on 8 m cells, and reports the share
of each class with w > 0.5:

- developed: NLCD 22, 23, 24 (low to high intensity). Should be high (true positives).
- natural: NLCD 41, 42, 43, 52, 71, 90, 95 (forest, shrub, grassland, wetlands). Should
  be about 0 (false positives).
- shoreline benches: natural cells within +-SHORE_BAND m of the Bonneville and Provo
  shoreline elevations, found in the data as the two strongest peaks of the elevation
  histogram of gentle (slope < 6 deg) natural cells between 1,400 and 1,700 m.
- scarps: natural cells with 8 m slope above 12 deg inside the gentle region the tool
  works in (terrace risers, shoreline scarps, creek banks).
- stream banks: natural cells 0 to 150 m from any OSM waterway line (named or not).

Usage: /data/stw/.venv/bin/python -I unhuman_check.py WDIR SRC.tif [SRC.tif ...] [--json OUT]
"""
import argparse
import json
import os
from pathlib import Path

import numpy as np
import rasterio
from pyproj import Transformer
from scipy import ndimage

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
NLCD = STW / "raw/ecology/nlcd/nlcd2021_aoi.tif"
OSM = STW / "raw/osm_waterways/slc_waterways_2026-12-11.json"
B = 8
DEVELOPED = (22, 23, 24)
NATURAL = (41, 42, 43, 52, 71, 90, 95)
SHORE_BAND = 12.0  # m


def block_median(a, b):
    ny, nx = a.shape[0] // b, a.shape[1] // b
    v = a[: ny * b, : nx * b].reshape(ny, b, nx, b).transpose(0, 2, 1, 3).reshape(ny, nx, b * b)
    import warnings
    with warnings.catch_warnings():
        warnings.simplefilter("ignore", RuntimeWarning)
        return np.nanmedian(v, axis=2)


def block_mean(a, b):
    ny, nx = a.shape[0] // b, a.shape[1] // b
    return a[: ny * b, : nx * b].reshape(ny, b, nx, b).mean(axis=(1, 3))


PLANAR_RMS = 0.02  # m: an 8 m block this close to a plane is a graded surface (pad, street, lot)


def plane_rms(a, b):
    """RMS residual of a least-squares plane in each b x b block."""
    ny, nx = a.shape[0] // b, a.shape[1] // b
    v = a[: ny * b, : nx * b].reshape(ny, b, nx, b).transpose(0, 2, 1, 3).reshape(ny * nx, b * b).astype(np.float64)
    yy, xx = np.mgrid[0:b, 0:b]
    D = np.stack([np.ones(b * b), xx.ravel(), yy.ravel()], 1)
    R = np.eye(b * b) - D @ np.linalg.pinv(D)
    out = np.sqrt(np.mean((v @ R.T) ** 2, axis=1)).reshape(ny, nx)
    return out.astype(np.float32)


def nlcd_at(E, N):
    t = Transformer.from_crs("EPSG:26912", "EPSG:5070", always_xy=True)
    x, y = t.transform(E.ravel(), N.ravel())
    with rasterio.open(NLCD) as s:
        r, c = rasterio.transform.rowcol(s.transform, x, y)
        r, c = np.asarray(r), np.asarray(c)
        a = s.read(1)
        ok = (r >= 0) & (r < a.shape[0]) & (c >= 0) & (c < a.shape[1])
        out = np.zeros(r.shape, np.uint8)
        out[ok] = a[r[ok], c[ok]]
    return out.reshape(E.shape)


def stream_dist(E, N):
    """Distance (m) from each 8 m cell centre to the nearest OSM waterway line."""
    d = json.loads(OSM.read_text())
    to_utm = Transformer.from_crs("EPSG:4326", "EPSG:26912", always_xy=True)
    e0, n0 = E[0, 0] - B / 2, N[0, 0] + B / 2
    ny, nx = E.shape
    hit = np.zeros((ny, nx), bool)
    for el in d["elements"]:
        if el.get("tags", {}).get("tunnel") or el.get("tags", {}).get("waterway") not in ("river", "stream", "brook"):
            continue
        g = el.get("geometry") or []
        if len(g) < 2:
            continue
        xe, yn = to_utm.transform([p["lon"] for p in g], [p["lat"] for p in g])
        for a in range(len(xe) - 1):
            n = int(max(abs(xe[a + 1] - xe[a]), abs(yn[a + 1] - yn[a])) / 2) + 2
            c = np.floor((np.linspace(xe[a], xe[a + 1], n) - e0) / B).astype(int)
            r = np.floor((n0 - np.linspace(yn[a], yn[a + 1], n)) / B).astype(int)
            ok = (r >= 0) & (r < ny) & (c >= 0) & (c < nx)
            hit[r[ok], c[ok]] = True
    return ndimage.distance_transform_edt(~hit) * B


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("wdir")
    ap.add_argument("src", nargs="+")
    ap.add_argument("--json", default=None)
    ap.add_argument("--within", default=None, help="E,N,R (UTM 12N, m): only cells within R of E,N")
    a = ap.parse_args()
    keys = ("z", "zn", "slope", "slope_g", "slope_gn", "dg", "w", "lc", "sd", "pl", "pln")
    cells = {k: [] for k in keys}
    for p in a.src:
        name = Path(p).stem
        wp = Path(a.wdir) / f"{name}_w.tif"
        npth = Path(a.wdir) / f"{name}_natural.tif"
        with rasterio.open(p) as s, rasterio.open(wp) as sw, rasterio.open(npth) as sn:
            e0, n0 = sw.transform.c, sw.transform.f
            c0, r0 = int(round(e0 - s.transform.c)), int(round(s.transform.f - n0))
            win = rasterio.windows.Window(c0, r0, sw.shape[1], sw.shape[0])
            z = s.read(1, window=win).astype(np.float32)
            z[z < -1e4] = np.nan
            w = sw.read(1).astype(np.float32) / 255.0
            zn = sn.read(1).astype(np.float32)
            zn[zn < -1e4] = np.nan
        z8, zn8, w8 = block_median(z, B), block_median(zn, B), block_mean(w, B)
        pl, pln = plane_rms(np.nan_to_num(z), B), plane_rms(np.nan_to_num(zn), B)
        del z, w, zn
        fill = np.nanmean(z8)

        def slope(a):
            gy, gx = np.gradient(a, B)
            return np.degrees(np.arctan(np.hypot(gx, gy)))

        zf, znf = np.where(np.isfinite(z8), z8, fill), np.where(np.isfinite(zn8), zn8, fill)
        # landform scale: Gaussian sigma 32 m (pads, streets and houses' grading are below it)
        g, gn = ndimage.gaussian_filter(zf, 32 / B), ndimage.gaussian_filter(znf, 32 / B)
        ny, nx = z8.shape
        E, N = np.meshgrid(e0 + (np.arange(nx) + 0.5) * B, n0 - (np.arange(ny) + 0.5) * B)
        lc = nlcd_at(E, N)
        sd = stream_dist(E, N)
        ok = np.isfinite(z8) & np.isfinite(zn8)
        if a.within:
            we, wn, wr = map(float, a.within.split(","))
            ok &= np.hypot(E - we, N - wn) <= wr
        for k, v in (("z", z8), ("zn", zn8), ("slope", slope(zf)), ("slope_g", slope(g)), ("slope_gn", slope(gn)),
                     ("dg", gn - g), ("w", w8), ("lc", lc), ("sd", sd), ("pl", pl), ("pln", pln)):
            cells[k].append(v[ok])
        print(name, "cells", int(ok.sum()), flush=True)
    c = {k: np.concatenate(v) for k, v in cells.items()}
    nat = np.isin(c["lc"], NATURAL)
    dev = np.isin(c["lc"], DEVELOPED)
    # shoreline elevations: peaks of the gentle natural elevation histogram, 1,400 to 1,700 m
    sel = nat & (c["slope"] < 6.0) & (c["z"] > 1400) & (c["z"] < 1700)
    shore = []
    if sel.sum() > 1000:
        h, edges = np.histogram(c["z"][sel], bins=np.arange(1400, 1701, 4))
        hs = ndimage.uniform_filter1d(h.astype(float), 3)
        peaks = [i for i in range(1, len(hs) - 1) if hs[i] >= hs[i - 1] and hs[i] >= hs[i + 1]]
        for i in sorted(peaks, key=lambda i: -hs[i]):
            zc = 0.5 * (edges[i] + edges[i + 1])
            if all(abs(zc - s) > 60 for s in shore):
                shore.append(float(zc))
            if len(shore) == 2:
                break
    shore_m = np.zeros(c["z"].shape, bool)
    for s in shore:
        shore_m |= np.abs(c["z"] - s) < SHORE_BAND
    low = c["z"] < 1650  # the tool's elevation gate (ELEV_OUT)
    scarp = (c["slope_g"] > 8.0) & low  # landform-scale slope (32 m) above 8 deg
    classes = {
        "developed": dev,
        "natural": nat,
        "natural_below_1650m": nat & low,
        "shoreline_benches_natural": nat & shore_m,
        "shoreline_benches_developed": dev & shore_m,
        "scarps_natural": nat & scarp,
        "scarps_developed": dev & scarp,
        "stream_banks_natural_0_150m": nat & (c["sd"] < 150.0),
        "stream_banks_all_0_150m": (c["sd"] < 150.0) & low,
    }
    out = {"shoreline_elevations_m": shore, "shore_band_m": SHORE_BAND,
           "note": "dg: change of the 32 m Gaussian surface (landform scale); slope_ratio: mean 32 m slope after / before; "
                   f"planar: share of 8 m blocks within {PLANAR_RMS} m RMS of a plane (graded pads, streets, lots)",
           "classes": {}}
    for k, m in classes.items():
        n = int(m.sum())
        if not n:
            out["classes"][k] = {"cells_8m": 0}
            continue
        dg = np.abs(c["dg"][m])
        out["classes"][k] = {"cells_8m": n, "flagged_w_gt_0.5": float((c["w"][m] > 0.5).mean()),
                             "mean_w": float(c["w"][m].mean()),
                             "dg_p50_m": float(np.percentile(dg, 50)), "dg_p95_m": float(np.percentile(dg, 95)),
                             "slope_ratio": float(c["slope_gn"][m].mean() / max(c["slope_g"][m].mean(), 1e-6)),
                             "planar_before": float((c["pl"][m] < PLANAR_RMS).mean()),
                             "planar_after": float((c["pln"][m] < PLANAR_RMS).mean())}
    print(json.dumps(out, indent=1))
    if a.json:
        Path(a.json).write_text(json.dumps(out, indent=1))


if __name__ == "__main__":
    main()
