"""Floor for `terrain/lidar_rmse_m`: how well can ANY surface built from the lidar
predict a held-out 1 m post? Predicts each checkpoint from its raw neighbours only
(4-point cubic along rows and along columns, averaged; centre post excluded) in the
source grid and datum, and reports the same statistics as `terrain-metrics lidar`.

Usage: /data/stw/.venv/bin/python -I checkpoint_floor.py [OUT.json]
"""
import json
import os
import sys
from pathlib import Path

import numpy as np
import rasterio

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
RAW = STW / "raw/usgs_3dep_1m"
TILES = {  # project id -> list of (tile, column offset of the tile in metres east of 429994)
    1: [("USGS_1M_12_x43y450_UT_StatewideNCentral_2020_A20.tif", 0), ("USGS_1M_12_x44y450_UT_StatewideNCentral_2020_A20.tif", 10000)],
    2: [("USGS_1M_12_x43y450_UT_2023SaltLakeCo_C24.tif", 0)],
}


def stats(d):
    d = d[np.isfinite(d)]
    med = np.median(d)
    return {"n": int(d.size), "bias_mean": float(d.mean()), "rmse": float(np.sqrt((d * d).mean())),
            "median": float(med), "nmad": float(1.4826 * np.median(np.abs(d - med))),
            "p95_abs": float(np.quantile(np.abs(d), 0.95)), "max_abs": float(np.abs(d).max())}


def main():
    rec = np.fromfile(STW / "derived/terrain/v1/checkpoints.bin", "<f8").reshape(-1, 6)
    out = {}
    pred_all = np.full(len(rec), np.nan)
    true_all = np.full(len(rec), np.nan)
    slope_all = np.full(len(rec), np.nan)
    for proj, tiles in TILES.items():
        for name, coff in tiles:
            with rasterio.open(RAW / name) as src:
                a = src.read(1).astype(np.float64)
                tr = src.transform
            a[a < -1e4] = np.nan
            sel = np.where(rec[:, 3] == proj)[0]
            col = np.floor((rec[sel, 4] - tr.c) / tr.a).astype(int)
            row = np.floor((rec[sel, 5] - tr.f) / tr.e).astype(int)
            ok = (col >= 2) & (col < a.shape[1] - 2) & (row >= 2) & (row < a.shape[0] - 2)
            sel, col, row = sel[ok], col[ok], row[ok]
            c = lambda dr, dc: a[row + dr, col + dc]
            px = (-c(0, -2) + 9 * c(0, -1) + 9 * c(0, 1) - c(0, 2)) / 16
            py = (-c(-2, 0) + 9 * c(-1, 0) + 9 * c(1, 0) - c(2, 0)) / 16
            sx = (c(0, 1) - c(0, -1)) / 2
            sy = (c(1, 0) - c(-1, 0)) / 2
            pred_all[sel] = 0.5 * (px + py)
            true_all[sel] = c(0, 0)
            slope_all[sel] = np.degrees(np.arctan(np.hypot(sx, sy)))
    d = pred_all - true_all
    for proj, region in [(1, "mountains_2020_ql1"), (2, "valley_2023_slco")]:
        m = rec[:, 3] == proj
        out[region] = stats(d[m])
        for lo, hi, cls in [(0, 10, "slope_0_10"), (10, 30, "slope_10_30"), (30, 91, "slope_30_plus")]:
            out[f"{region}/{cls}"] = stats(d[m & (slope_all >= lo) & (slope_all < hi)])
    out["all"] = stats(d)
    for k, v in out.items():
        print(k, {a: round(b, 4) for a, b in v.items()})
    if len(sys.argv) > 1:
        Path(sys.argv[1]).write_text(json.dumps(out, indent=1))


if __name__ == "__main__":
    main()
