#!/usr/bin/env python3
"""Far-field structure of a grassland band (grass-0002 v13, evaluation only).

For a band of rows (the ground between the blades and the horizon in a render, or the
matching distances in a photo) prints, on 8-bit sRGB:
  rgb:      band mean
  lum_cv:   per row, std / mean of luminance after a horizontal 2 px box blur, averaged
            over rows: how much the band is not a flat colour (texture and patches). Rows
            are filtered horizontally only, so thin bands do not mix with what is above
            and below.
  lum_cv_patch: the same after an 8 px horizontal blur (patches, not pixel texture)
  chroma_sd: per-row std of (R - B) / (R + G + B) after the 8 px blur, averaged
Usage: farband.py IMAGE Y0 Y1 [X0 X1]  (one JSON line)
"""
import json, sys
import numpy as np
from PIL import Image

p, y0, y1 = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
im = Image.open(p).convert("RGB")
x0, x1 = (int(sys.argv[4]), int(sys.argv[5])) if len(sys.argv) > 5 else (0, im.size[0])
raw = np.asarray(im, dtype=np.float64)[y0:y1, x0:x1]
def hblur(a, n):
    k = np.ones(n) / n
    return np.apply_along_axis(lambda r: np.convolve(r, k, mode="valid"), 1, a)
L = raw @ np.array([0.2126, 0.7152, 0.0722])
def cv(n):
    b = hblur(L, n)
    return float((b.std(axis=1) / b.mean(axis=1)).mean())
ch = (raw[..., 0] - raw[..., 2]) / raw.sum(axis=2).clip(1)
chroma = float(hblur(ch, 8).std(axis=1).mean())
print(json.dumps({"img": p.split("/")[-1], "rows": [y0, y1], "rgb": raw.mean(axis=(0, 1)).round(1).tolist(), "lum_cv": round(cv(2), 4), "lum_cv_patch": round(cv(8), 4), "chroma_sd": round(chroma, 4)}))
