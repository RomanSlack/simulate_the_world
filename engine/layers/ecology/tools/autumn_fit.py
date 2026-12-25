"""Reads the HLS sample of autumn_phenology.py: colour and NDVI of each community through
autumn by elevation and aspect, and the turn and drop days they give (proposed ADR 0130).
Usage: python -I autumn_fit.py [curves|fit]"""
import os, re, sys
from pathlib import Path

import numpy as np

OUT = Path(os.environ.get("OUT", "/data/stw/derived/ecology/autumn"))
M = np.array([[0.8376, 0.3125, -0.1501], [0.0600, 0.7085, 0.2315], [-0.1376, -0.0546, 1.1922]])  # materials bands.rs
GROUPS = {"aspen": (4, 19), "aspen-conifer": (5, 14, 18), "maple": (3, 11), "oak": (2, 8, 17), "montane riparian": (16, 24),
          "valley riparian": (12,), "sagebrush": (0, 6, 13), "grass": (23, 28, 29), "mahogany": (22,), "conifer": (7, 10, 21, 15)}


def load():
    s = dict(np.load(OUT / "sample.npz"))
    v, doy, year, snow = [], [], [], []
    for p in sorted((OUT / "g").glob("HLS*.npz")):
        if p.name.endswith(".tmp.npz"):
            continue
        z = np.load(p)
        if (z["v"][0] > 0).sum() < 500:
            continue
        m = re.search(r"\.(\d{4})(\d{3})T", p.name)
        v.append(z["v"]); snow.append(z["snow"]); doy.append(int(m[2])); year.append(int(m[1]))
    return s, np.stack(v), np.array(doy), np.array(year), np.stack(snow)


def main():
    s, v, doy, year, snow = load()
    print(len(doy), "granules", s["id"].size, "pixels")
    bins = np.arange(205, 331, 9)
    for g, ids in GROUPS.items():
        sel = np.isin(s["id"], ids)
        z = s["z"]
        lo = 1500 if g not in ("valley riparian", "sagebrush", "grass") else 1250
        for a in range(lo, 3300, 300):
            for name, asp in (("all", np.ones(len(z), bool)),):
                m = sel & (z >= a) & (z < a + 300) & asp
                # closed summer canopy for the woody groups
                if m.sum() < 400:
                    continue
                w = v[:, :, m].astype(np.float32) / 1e4
                w[:, :, :][np.broadcast_to((w[:, :1] == 0), w.shape)] = np.nan
                nd = (w[:, 3] - w[:, 2]) / (w[:, 3] + w[:, 2])
                if g in ("aspen", "maple", "oak", "montane riparian", "aspen-conifer"):
                    su = np.nanmedian(nd[doy < 235], 0)
                    keep = su > (0.75 if g != "oak" else 0.65)
                    w, nd = w[:, :, keep], nd[:, keep]
                    if keep.sum() < 200:
                        continue
                print(f"{g} {a}-{a+300} m n={w.shape[2]}")
                for b in bins:
                    q = (doy >= b) & (doy < b + 9)
                    if q.sum() < 1:
                        continue
                    x = w[q]; ndq = nd[q]
                    ok = np.isfinite(ndq) & (x[:, 2] < 0.35)  # not snow
                    if ok.sum() < 300:
                        continue
                    bgr = [np.median(x[:, k][ok]) for k in (2, 1, 0)]
                    rgb = M @ np.array(bgr)
                    print(f"  {b+4:3d}  rgb {rgb[0]:.3f} {rgb[1]:.3f} {rgb[2]:.3f}  r/g {rgb[0]/rgb[1]:.2f}  ndvi {np.median(ndq[ok]):.2f}  swir {np.median(x[:,4][ok]):.2f} n {ok.sum()}")


main()
