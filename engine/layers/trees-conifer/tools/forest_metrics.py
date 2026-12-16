#!/usr/bin/env python3
"""Mountain-band metrics of a render or photo (trees-conifer-0015).

Usage: forest_metrics.py IMAGE [IMAGE ...]

The band is every non-sky pixel above the bottom 8% of the frame (foreground and houses).
Sky: blue dominates (b > g > r) and b > 0.35, or the pixel lies above the skyline found per
column. Reported per image, as one JSON line:
  lab:        CIELAB mean (L*, a*, b*) of the band, sRGB D65 assumed.
  contrast:   standard deviation of L* band-passed at 2, 4, 8, 16, 32 px (difference of
              Gaussians, sigma s/2 minus s): the local contrast spectrum. Crowns 3 to 8 px wide
              show at 4 and 8 px, stands at 16 and 32 px.
  dark:       dark-stand fraction: share of band pixels more than 25% darker in L* than the
              band's 64 px local median (dark crowns and clumps against their surroundings).
"""
import json
import sys

import numpy as np
from PIL import Image
from scipy import ndimage


def srgb_to_lab(rgb):
    c = rgb.astype(np.float64) / 255.0
    lin = np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
    m = np.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]])
    xyz = lin @ m.T / np.array([0.95047, 1.0, 1.08883])
    f = np.where(xyz > 216 / 24389, np.cbrt(xyz), (24389 / 27 * xyz + 16) / 116)
    return np.stack([116 * f[..., 1] - 16, 500 * (f[..., 0] - f[..., 1]), 200 * (f[..., 1] - f[..., 2])], -1)


def band_mask(rgb):
    c = rgb.astype(np.float64) / 255.0
    r, g, b = c[..., 0], c[..., 1], c[..., 2]
    sky = (b > g) & (g > r) & (b > 0.35) & (b - r > 0.15)
    h, w = sky.shape
    # Skyline per column: first row from the top that is not sky in a run of 4.
    ground = np.zeros_like(sky)
    for x in range(w):
        col = ~sky[:, x]
        run = np.convolve(col.astype(int), np.ones(4, int), "valid") == 4
        y0 = int(np.argmax(run)) if run.any() else h
        ground[y0:, x] = True
    ground[int(h * 0.92):, :] = False
    return ground


def metrics(path):
    rgb = np.asarray(Image.open(path).convert("RGB"))
    mask = band_mask(rgb)
    lab = srgb_to_lab(rgb)
    L = lab[..., 0]
    inner = ndimage.binary_erosion(mask, iterations=40)
    out = {"image": path, "band_px": int(mask.sum())}
    out["lab"] = [round(float(lab[..., i][mask].mean()), 2) for i in range(3)]
    # Fill the sky with the band mean so filters do not see the skyline edge.
    Lf = np.where(mask, L, L[mask].mean())
    spec = {}
    for s in (2, 4, 8, 16, 32):
        dog = ndimage.gaussian_filter(Lf, s / 2) - ndimage.gaussian_filter(Lf, s)
        spec[str(s)] = round(float(dog[inner].std()), 3)
    out["contrast"] = spec
    # 64 px local median, computed at 1/8 resolution (a full-size median filter takes minutes).
    small = ndimage.median_filter(Lf[::8, ::8], size=8)
    med = np.repeat(np.repeat(small, 8, 0), 8, 1)[: Lf.shape[0], : Lf.shape[1]]
    dark = (L < 0.75 * med) & inner
    out["dark"] = round(float(dark.sum() / max(inner.sum(), 1)), 4)
    return out


if __name__ == "__main__":
    for p in sys.argv[1:]:
        print(json.dumps(metrics(p)))
