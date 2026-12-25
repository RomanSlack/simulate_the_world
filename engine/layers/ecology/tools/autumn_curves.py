"""Autumn curves by species from the HLS sample (autumn_phenology.py): turn day against
elevation and aspect, and canopy colour over days since the turn. Writes autumn_curves.csv.

    OUT=... python -I autumn_curves.py curves.csv
"""
import os
import sys
import warnings
from pathlib import Path

import numpy as np

warnings.simplefilter("ignore")
OUT = Path(os.environ["OUT"])
# bands 1/4/3 (red, green, blue) to linear Rec.709: the optics lane's matrix (ADR 0117)
M = np.array([[0.8376, 0.3125, -0.1501], [0.0600, 0.7085, 0.2315], [-0.1376, -0.0546, 1.1922]], np.float32)
# community ids (data/community_ids.csv), least elevation (km), least summer NDVI
GROUPS = {"aspen": ((4, 19), 2.25, 0.75), "maple": ((3, 11), 1.5, 0.75), "oak": ((2, 8, 17), 1.5, 0.68),
          "riparian_montane": ((16, 24), 1.5, 0.75), "riparian_valley": ((12,), 0.0, 0.6), "herb": ((23, 28, 29, 0, 6, 13), 1.6, 0.5)}


def main():
    s = np.load(OUT / "sample.npz")
    files = sorted((OUT / "g").glob("*.npz"))
    v, doy = [], []
    for f in (f for f in files if ".tmp" not in f.name):
        g = np.load(f)
        if "v" not in g.files:
            continue
        a = g["v"].T.astype(np.float32) / 1e4
        snow = g["snow"].astype(bool)
        a[snow | (a[:, 0] == 0) | (a[:, 2] > 0.35)] = np.nan
        v.append(a)
        doy.append(int(f.stem.split(".")[3][4:7]))
    w, doy = np.stack(v), np.array(doy, np.float32)
    print(len(doy), "granules")
    nd = (w[:, :, 3] - w[:, :, 2]) / (w[:, :, 3] + w[:, :, 2])
    rgb = w[:, :, [2, 1, 0]] @ M.T
    rows = []
    for name, (ids, zmin, ndmin) in GROUPS.items():
        idx = np.flatnonzero(np.isin(s["id"], ids) & (s["z"] > 1000 * zmin))
        su = np.nanmedian(nd[doy < 240][:, idx], 0)
        la = np.nanmedian(nd[doy > 300][:, idx], 0)
        idx = idx[(su > ndmin) & (su - la > 0.15)]
        if len(idx) < 100:
            print(name, "few", len(idx))
            continue
        r = rgb[:, idx, 0] / np.maximum(rgb[:, idx, 1], 1e-3)
        r0 = np.nanmedian(r[doy < 240], 0)
        late = np.where(((doy > 255) & (doy < 305))[:, None], r, np.nan)
        rp = np.nanpercentile(late, 85, axis=0)
        use = doy < 300
        best, turn = np.full(len(idx), np.inf), np.zeros(len(idx))
        for t in np.arange(245, 312, 1.0):
            m = r0 + (rp - r0) / (1 + np.exp(-(doy[use][:, None] - t) / 4.0))
            e = np.nanmean(np.abs(r[use] - m), 0)
            q = e < best
            best[q], turn[q] = e[q], t
        ok = (turn > 248) & (turn < 309) & (rp - r0 > 0.12)
        idx, turn, r0, rp = idx[ok], turn[ok], r0[ok], rp[ok]
        A = np.stack([np.ones(len(idx)), s["z"][idx] / 1000 - 2.1, s["south"][idx], s["east"][idx]], 1)
        res = np.zeros(len(idx))
        for _ in range(5):
            k = np.abs(res) < 12
            c = np.linalg.lstsq(A[k], turn[k], rcond=None)[0]
            res = turn - A @ c
        mad = np.median(np.abs(res))
        print(f"{name} n {len(idx)} day {c[0]:.1f} per km {c[1]:+.1f} south {c[2]:+.1f} east {c[3]:+.1f} MAD {mad:.1f} z {np.median(s['z'][idx]):.0f} peak r/g {np.percentile(rp, [10, 50, 90]).round(2)}")
        # relative to the fitted (not the pixel's own) day: the curve includes the population's spread
        d = doy[:, None] - (A @ c)[None]
        X, N = rgb[:, idx], nd[:, idx]
        base = [np.nanmedian(X[:, :, k][(d < -25) & np.isfinite(N)]) for k in range(3)]
        lo = -24
        while lo < 48:
            q = (d >= lo) & (d < lo + 4) & np.isfinite(N)
            if q.sum() > 300:
                m = [np.median(X[:, :, k][q]) for k in range(3)]
                rows.append((name, lo + 2, *m, *base, np.median(N[q]), int(q.sum())))
            lo += 4
    with open(sys.argv[1], "w") as f:
        f.write("group,days_since_turn,r,g,b,summer_r,summer_g,summer_b,ndvi,samples\n")
        for x in rows:
            f.write(",".join(x[0:1] + (str(x[1]),) + tuple(f"{y:.4f}" for y in x[2:9]) + (str(x[9]),)) + "\n")


main()
