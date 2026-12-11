#!/usr/bin/env python3
"""Quick check: row-band mean colour of an engine image (box-downsampled) vs its reference.
Usage: python3 bands.py <engine.f32> <ref.f32> <engine WxH> [scale]"""
import sys

import numpy as np

e_path, r_path, res = sys.argv[1:4]
s = int(sys.argv[4]) if len(sys.argv) > 4 else 2
w, h = map(int, res.split("x"))
e = np.fromfile(e_path, dtype=np.float32).reshape(h, w, 3)
r = np.fromfile(r_path, dtype=np.float32).reshape(h // s, w // s, 3)
e2 = e[: h // s * s, : w // s * s].reshape(h // s, s, w // s, s, 3).mean((1, 3))
rows = h // s
for k in range(8):
    r0, r1 = rows * k // 8, rows * (k + 1) // 8
    a = e2[r0:r1].reshape(-1, 3).mean(0)
    b = r[r0:r1].reshape(-1, 3).mean(0)
    if b.sum() < 1e-9:
        continue
    print(f"rows {r0:4d}-{r1:4d}  eng {a.round(4)}  ref {b.round(4)}  ratio {(a / np.maximum(b, 1e-9)).round(3)}")
