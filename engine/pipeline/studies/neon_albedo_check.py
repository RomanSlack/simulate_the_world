"""Is terrain's June albedo green-biased on the Wasatch front's lower slopes? NEON AOP
reflectance over Red Butte Canyon, aggregated to the albedo pages' level-18 cells, against
terrain's v3-june (HLS, no topographic correction) and v4-june (HLS with the C-correction,
terrain-0022) on the same cells, split by slope and aspect (shrubs, for the lead, 2026-12-12).

NEON DP3.30006.002 is bidirectional surface reflectance (BRDF and topographic correction
applied), 1 m, flown 2026-07 (REDB visit 6); terrain's June window is day 161 to 185, so the
season differs by about 3 to 5 weeks (drier grass in NEON). Slope and aspect come from the
NEON 1 m DTM (DP3.30024.001), a plane fit per cell.

Bands at the albedo pages' render channels (MODIS bands 1, 4, 3): R 620-670, G 545-565,
B 459-479 nm; the Sentinel-2 bands of neon_redb_canopy.py are kept too (B4, B3, B2).

  extract:  per tile in $STW_DATA/studies/neon_redb/plan.json (plus EXTRA), download to
            $NEON_TMP, aggregate, append one json line per tile to
            $STW_DATA/studies/neon_redb/albedo_cells.jsonl (skips done tiles), delete.
  summary:  NEON against v3-june and v4-june by slope and aspect class.
"""
import json
import os
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "layers/terrain/tools"))
from neon_redb_canopy import BUCKET, CHM, OUT, REFL, STW, TMP, fetch  # noqa: E402

DTM = BUCKET + "/DiscreteLidar/DTMGtif/NEON_D15_REDB_DP3_{e}_{n}_DTM.tif"
LEVEL = 18
BANDS = {"R": (620, 670), "G": (545, 565), "B": (459, 479), "B4": (650, 680), "B3": (543, 578), "B2": (458, 523)}
ALB = {v: STW / f"derived/terrain/albedo/{v}" for v in ("v3-june", "v4-june")}
# lower-slope foothill tiles west and south of the plan's thicket tiles (Red Butte mouth)
EXTRA = [(430000, 4513000), (430000, 4514000), (431000, 4513000), (431000, 4514000)]
CELLS = OUT / "albedo_cells.jsonl"


def reduce_tile(e, n):
    import h5py
    import rasterio
    from rasterio.warp import transform
    h5 = fetch(REFL.format(e=e, n=n), TMP / f"{e}_{n}.h5")
    dtmp = fetch(DTM.format(e=e, n=n), TMP / f"{e}_{n}_dtm.tif")
    chmp = fetch(CHM.format(e=e, n=n), TMP / f"{e}_{n}_chm.tif")
    try:
        with h5py.File(h5, "r") as f:
            g = f["REDB"]["Reflectance"]
            data = g["Reflectance_Data"]
            scale = float(data.attrs.get("Scale_Factor", 10000.0))
            nodata = float(data.attrs.get("Data_Ignore_Value", -9999.0))
            wl = g["Metadata"]["Spectral_Data"]["Wavelength"][:]
            lo = np.where(wl >= 455)[0][0]
            hi = np.where(wl <= 685)[0][-1]
            sub = data[:, :, lo:hi + 1].astype(np.float32)
            wl = wl[lo:hi + 1]
        valid = sub[..., 0] != nodata
        bands = {}
        for b, (a, z) in BANDS.items():
            idx = np.where((wl >= a) & (wl <= z))[0]
            bands[b] = sub[..., idx].mean(-1) / scale
        del sub
        with rasterio.open(dtmp) as src:
            dtm = src.read(1).astype(np.float64)
        with rasterio.open(chmp) as src:
            chm = src.read(1).astype(np.float32)
    finally:
        for p in (h5, dtmp, chmp):
            p.unlink(missing_ok=True)
    rows, cols = valid.shape
    # pixel centres: row 0 is the north edge
    E, N = np.meshgrid(e + 0.5 + np.arange(cols), n + rows - 0.5 - np.arange(rows))
    lon, lat = (np.array(v) for v in transform("EPSG:32612", "EPSG:4326", E.ravel().tolist(), N.ravel().tolist()))
    from albedo_fetch import latlon_to_face_cell
    face, i, j = latlon_to_face_cell(lat, lon, LEVEL)
    key = (face.astype(np.int64) << 40) | (i.astype(np.int64) << 20) | j.astype(np.int64)
    ok = valid.ravel() & (dtm.ravel() > -1000)
    keys, inv = np.unique(key[ok], return_inverse=True)
    K = len(keys)

    def s(x):
        return np.bincount(inv, weights=x, minlength=K)
    cnt = np.bincount(inv, minlength=K).astype(float)
    ee, nn, zz = E.ravel()[ok], N.ravel()[ok], dtm.ravel()[ok]
    ee, nn = ee - e - 500.0, nn - n - 500.0  # keep the normal equations well conditioned
    Se, Sn, Sz = s(ee), s(nn), s(zz)
    See, Snn, Sen, Sez, Snz = s(ee * ee), s(nn * nn), s(ee * nn), s(ee * zz), s(nn * zz)
    c = np.maximum(cnt, 1)
    # centred moments, then the 2 x 2 least-squares plane gradient per cell
    cee, cnn, cen = See - Se * Se / c, Snn - Sn * Sn / c, Sen - Se * Sn / c
    cez, cnz = Sez - Se * Sz / c, Snz - Sn * Sz / c
    det = np.where(np.abs(cee * cnn - cen * cen) > 1e-9, cee * cnn - cen * cen, np.nan)
    gx, gy = (cnn * cez - cen * cnz) / det, (cee * cnz - cen * cez) / det
    slope = np.degrees(np.arctan(np.hypot(gx, gy)))
    aspect = (np.degrees(np.arctan2(-gx, -gy)) + 360) % 360  # downslope direction, 0 = N
    cover = s((chm.ravel()[ok] >= 2).astype(float)) / c
    means = {b: s(v.ravel()[ok].astype(np.float64)) / c for b, v in bands.items()}
    out = []
    for q in np.flatnonzero(cnt >= 600):  # cells cut by the tile edge dropped (a full cell is about 1400 px)
        k = int(keys[q])
        rec = {"f": k >> 40, "i": (k >> 20) & 0xFFFFF, "j": k & 0xFFFFF, "px": int(cnt[q]),
               "slope": round(float(slope[q]), 1), "aspect": round(float(aspect[q])), "cover2m": round(float(cover[q]), 3)}
        for b in bands:
            rec[b] = round(float(means[b][q]), 4)
        out.append(rec)
    return out


def extract():
    TMP.mkdir(parents=True, exist_ok=True)
    done = set()
    if CELLS.exists():
        done = {(r["e"], r["n"]) for r in map(json.loads, CELLS.read_text().splitlines())}
    tiles = [(c["e"], c["n"]) for c in json.loads((OUT / "plan.json").read_text())] + EXTRA
    for e, n in tiles:
        if (e, n) in done:
            print("skip", e, n)
            continue
        try:
            cells = reduce_tile(e, n)
        except Exception as ex:  # a missing tile (404) is reported and skipped
            print("fail", e, n, ex, flush=True)
            continue
        with open(CELLS, "a") as fh:
            fh.write(json.dumps({"e": e, "n": n, "cells": cells}) + "\n")
        print(e, n, len(cells), "cells", flush=True)


def albedo_at(version, f, i, j):
    from build_albedo import BORDER, PAGE, read_written
    pages = read_written(ALB[version], LEVEL)
    res = np.full((len(f), 3), np.nan)
    for q, (ff, ii, jj) in enumerate(zip(f, i, j)):
        p = pages.get((ff, ii // PAGE, jj // PAGE))
        if p is None:
            continue
        v = p[jj % PAGE + BORDER, ii % PAGE + BORDER]
        if v[3] > 0.5:
            res[q] = v[:3] / v[3]
    return res


def summary():
    cells = [c for r in map(json.loads, CELLS.read_text().splitlines()) for c in r["cells"]]
    f = np.array([c["f"] for c in cells]); i = np.array([c["i"] for c in cells]); j = np.array([c["j"] for c in cells])
    neon = np.array([[c["R"], c["G"], c["B"]] for c in cells])
    s2 = np.array([[c["B4"], c["B3"], c["B2"]] for c in cells])
    slope = np.array([c["slope"] for c in cells]); aspect = np.array([c["aspect"] for c in cells])
    cover = np.array([c["cover2m"] for c in cells])
    alb = {v: albedo_at(v, f, i, j) for v in ALB}
    ok = np.isfinite(alb["v4-june"][:, 0]) & np.isfinite(alb["v3-june"][:, 0])
    print(f"{len(cells)} cells, {ok.sum()} with both albedo versions; NEON R/G/B vs S2 B4/B3/B2 mean diff {np.round((neon - s2)[ok].mean(0), 4)}")

    def line(name, m):
        if m.sum() < 20:
            print(f"{name:28s} n {m.sum():5d}")
            return
        a, b3, b4 = neon[m].mean(0), alb["v3-june"][m].mean(0), alb["v4-june"][m].mean(0)
        print(f"{name:28s} n {m.sum():5d}  NEON {a.round(4)} r/g {a[0] / a[1]:.2f}  v3 {b3.round(4)} r/g {b3[0] / b3[1]:.2f}  "
              f"v4 {b4.round(4)} r/g {b4[0] / b4[1]:.2f}  v4/NEON {(b4 / a).round(2)}  cover {cover[m].mean():.2f}")
    line("all", ok)
    for lo, hi in ((0, 10), (10, 20), (20, 30), (30, 40), (40, 90)):
        line(f"slope {lo}-{hi}", ok & (slope >= lo) & (slope < hi))
    asp = {"N": (315, 45), "E": (45, 135), "S": (135, 225), "W": (225, 315)}
    for k, (lo, hi) in asp.items():
        am = ((aspect >= lo) | (aspect < hi)) if lo > hi else ((aspect >= lo) & (aspect < hi))
        line(f"aspect {k} (slope >= 15)", ok & am & (slope >= 15))
        line(f"aspect {k} (slope >= 30)", ok & am & (slope >= 30))
    # illumination at the NEON overpass (canopy.jsonl meta: sun zenith about 41, azimuth about
    # 102 deg, morning): a residual that follows it is NEON's topographic correction, not ours
    z, az = np.radians(41.3), np.radians(101.8)
    cosi = np.cos(z) * np.cos(np.radians(slope)) + np.sin(z) * np.sin(np.radians(slope)) * np.cos(az - np.radians(aspect))
    for lo, hi in ((-1, 0.5), (0.5, 0.7), (0.7, 0.85), (0.85, 1.01)):
        line(f"NEON cos_i {lo}-{hi}", ok & (cosi >= lo) & (cosi < hi))
    for lo, hi in ((0, 0.2), (0.2, 0.5), (0.5, 1.01)):
        line(f"cover2m {lo}-{hi}", ok & (cover >= lo) & (cover < hi))
    d = (alb["v4-june"] - neon)[ok]
    print("per-cell v4 - NEON: mean", d.mean(0).round(4), "sd", d.std(0).round(4),
          "corr R/G/B", [round(float(np.corrcoef(alb['v4-june'][ok][:, c], neon[ok][:, c])[0, 1]), 2) for c in range(3)])


if __name__ == "__main__":
    {"extract": extract, "summary": summary}[sys.argv[1]]()
