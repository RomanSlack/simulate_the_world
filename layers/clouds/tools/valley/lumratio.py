#!/usr/bin/env python3
"""clouds-0012: cloud / sky luminance ratios of images (renders or photos), in linear sRGB.
Sky pixels: blue (b - r > 0.06 in sRGB, saturation > 0.18); cloud pixels: grey (saturation
< 0.12) and brighter than 0.6 x the sky median (excludes terrain). Only the image's top
`--top` fraction is used (sky part). Prints per image and the median over images:
  bright = p95 cloud / median sky (sunlit faces), dark = p10 cloud / median sky (bases);
  white r/g, b/g = linear colour of the brightest fifth of cloud pixels (1, 1 = neutral).
  lumratio.py [--top 0.55] IMG_OR_DIR...
"""
import os
import sys

import numpy as np
from PIL import Image

args = sys.argv[1:]
top = 0.55
if args[:1] == ["--top"]:
    top, args = float(args[1]), args[2:]
files = []
for a in args:
    files += [os.path.join(a, f) for f in sorted(os.listdir(a))] if os.path.isdir(a) else [a]
files = [f for f in files if f.lower().endswith((".png", ".jpg", ".jpeg"))]
rows = []
for f in files:
    im = np.asarray(Image.open(f).convert("RGB"), dtype=np.float32) / 255.0
    im = im[: int(im.shape[0] * top)]
    mx, mn = im.max(2), im.min(2)
    sat = (mx - mn) / np.maximum(mx, 1e-3)
    lin = np.where(im <= 0.04045, im / 12.92, ((im + 0.055) / 1.055) ** 2.4)
    Y = lin @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)
    sky = (im[..., 2] - im[..., 0] > 0.06) & (sat > 0.18)
    if sky.sum() < 500:
        continue
    ys = float(np.median(Y[sky]))
    cl = (sat < 0.12) & (Y > 0.6 * ys)
    if cl.sum() < 500:
        continue
    yc = Y[cl]
    wc = lin[cl][yc >= np.percentile(yc, 80)].mean(0)  # colour of the brightest cloud fifth
    rows.append((os.path.basename(f), np.percentile(yc, 95) / ys, np.percentile(yc, 10) / ys, cl.mean(),
                 wc[0] / wc[1], wc[2] / wc[1]))
for r in rows:
    print(f"{r[0]:28s} bright {r[1]:5.2f} dark {r[2]:5.2f} cloudfrac {r[3]:.2f} white r/g {r[4]:.3f} b/g {r[5]:.3f}")
if rows:
    a = np.array([r[1:] for r in rows])
    print(f"MEDIAN over {len(rows)}: bright {np.median(a[:, 0]):.2f} dark {np.median(a[:, 1]):.2f} "
          f"white r/g {np.median(a[:, 3]):.3f} b/g {np.median(a[:, 4]):.3f}")
