#!/usr/bin/env python3
"""Radiance spread of a ground region (camera-optics-0010's measure, grass-0002 v13).

Linearises sRGB, takes luminance in rows Y0..Y1 (and columns X0..X1) and prints p95/p5,
p50, the dark end as L* at p5, and the band's mean chroma C* (CIELAB, D65).
Usage: spread.py IMAGE Y0 Y1 [X0 X1]
"""
import json, sys
import numpy as np
from PIL import Image

im = np.asarray(Image.open(sys.argv[1]).convert("RGB"), dtype=np.float64) / 255.0
y0, y1 = int(sys.argv[2]), int(sys.argv[3])
x0, x1 = (int(sys.argv[4]), int(sys.argv[5])) if len(sys.argv) > 5 else (0, im.shape[1])
a = im[y0:y1, x0:x1]
lin = np.where(a <= 0.04045, a / 12.92, ((a + 0.055) / 1.055) ** 2.4)
Y = lin @ np.array([0.2126, 0.7152, 0.0722])
p5, p50, p95 = np.percentile(Y, [5, 50, 95])
Lstar = lambda y: 116 * np.cbrt(y) - 16 if y > 0.008856 else 903.3 * y
M = np.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]])
xyz = lin.reshape(-1, 3) @ M.T / np.array([0.9505, 1.0, 1.089])
f = np.where(xyz > 0.008856, np.cbrt(xyz), 7.787 * xyz + 16 / 116)
A, B = 500 * (f[:, 0] - f[:, 1]), 200 * (f[:, 1] - f[:, 2])
print(json.dumps({"img": sys.argv[1].split("/")[-1], "p95_p5": round(p95 / max(p5, 1e-6), 2), "L_p5": round(Lstar(p5), 1), "L_p50": round(Lstar(p50), 1), "C": round(float(np.hypot(A, B).mean()), 1)}))
