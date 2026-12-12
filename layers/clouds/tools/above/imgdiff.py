#!/usr/bin/env python3
"""clouds-0011: image change of a still against a reference, on cloud pixels.
  imgdiff.py REF.png IMG.png [IMG.png ...] -> mean |diff| and p99 |diff| (8-bit sRGB) over pixels
  where either image is cloud (bright, low saturation), plus over the whole frame."""
import sys

import numpy as np
from PIL import Image


def load(p):
    return np.asarray(Image.open(p).convert("RGB")).astype(np.float64)


def cloud(a):
    mx, mn = a.max(axis=2), a.min(axis=2)
    return (mx > 150) & ((mx - mn) / np.maximum(mx, 1) < 0.25)


ref = load(sys.argv[1])
for p in sys.argv[2:]:
    a = load(p)
    d = np.abs(a - ref).mean(axis=2)
    m = cloud(a) | cloud(ref)
    cm = f"cloud mean {d[m].mean():.2f} p99 {np.percentile(d[m], 99):.1f}" if m.any() else "no cloud px"
    print(f"{p}: cloud px {m.mean():.3f}, {cm}; frame mean {d.mean():.2f} p99 {np.percentile(d, 99):.1f}")
