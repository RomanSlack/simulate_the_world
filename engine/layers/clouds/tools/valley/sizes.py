#!/usr/bin/env python3
"""clouds-0012: cumulus size distribution of a cloud mask from `valley_view sizes`.

    python3 -I sizes.py MASK.u8 [--n 1600 --step 25]

Clouds are 8-connected components; size l = sqrt(area) (Neggers et al. 2003, "Size statistics
of cumulus cloud populations in large-eddy simulations", JAS 60: N(l) ~ l^-1.70 below a scale
break of 400 to 1250 m, steeper above). Prints the number density per log bin and the fitted
power-law slopes below and above 1 km (clouds of at least 4 cells, l >= 2 x step).
"""
import argparse

import numpy as np
from scipy import ndimage

ap = argparse.ArgumentParser()
ap.add_argument("mask")
ap.add_argument("--n", type=int, default=1600)
ap.add_argument("--step", type=float, default=25.0)
a = ap.parse_args()

m = np.fromfile(a.mask, dtype=np.uint8).reshape(a.n, a.n)
lab, k = ndimage.label(m, structure=np.ones((3, 3)))
area = np.bincount(lab.ravel())[1:] * a.step**2
l = np.sqrt(area)
l = l[l >= 2 * a.step]
bins = np.logspace(np.log10(2 * a.step), np.log10(max(l.max(), 4 * a.step) * 1.01), 16)
h, _ = np.histogram(l, bins)
c = np.sqrt(bins[1:] * bins[:-1])
dens = h / np.diff(bins)
print(f"clouds {len(l)}, cover {m.mean():.3f}, median l {np.median(l):.0f} m, l p90 {np.percentile(l, 90):.0f} m")
for ci, hi in zip(c, h):
    print(f"  l {ci:7.0f} m  n {hi}")


def slope(lo, hi):
    s = (c >= lo) & (c < hi) & (h > 0)
    if s.sum() < 3:
        return float("nan")
    return np.polyfit(np.log(c[s]), np.log(dens[s]), 1)[0]


print(f"slope 50 m to 1 km {slope(50, 1000):.2f}, above 1 km {slope(1000, 1e6):.2f} (Neggers 2003: -1.70 below the break)")
