#!/usr/bin/env python3
"""Near-field gate (grass-0002 v15): compare a candidate still with a reference still over
rows Y0..Y1 (owner view, pitch 2, eye 1.7 m: rows 660-1080 are about 4 to 40 m).

Prints: share of pixels whose luma differs by more than 8 levels; row-band means (rgb) of
both; and a lattice score per image: the 2D power spectrum of the Hann-windowed luma (mean
removed), each bin divided by the median of its radial ring, maximum over 4 to 120 cycles.
An isotropic irregular field scores about 10 to 20; a visible lattice or rows gives a
narrow peak far above that.
Usage: near_gate.py REF CAND [Y0 Y1]
"""
import json, sys
import numpy as np
from PIL import Image

def load(p): return np.asarray(Image.open(p).convert("RGB"), dtype=np.float64)
ref, cand = load(sys.argv[1]), load(sys.argv[2])
y0, y1 = (int(sys.argv[3]), int(sys.argv[4])) if len(sys.argv) > 4 else (660, 1080)
Y = lambda a: a @ np.array([0.2126, 0.7152, 0.0722])
r, c = ref[y0:y1], cand[y0:y1]

def lattice(a):
    L = Y(a); L = L - L.mean()
    h, w = L.shape
    win = np.outer(np.hanning(h), np.hanning(w))
    P = np.abs(np.fft.fftshift(np.fft.fft2(L * win))) ** 2
    yy, xx = np.indices(P.shape)
    fy = (yy - h // 2) / h * min(h, w); fx = (xx - w // 2) / w * min(h, w)
    rad = np.hypot(fx, fy).astype(int)
    out = 0.0
    for k in range(4, 121):
        m = rad == k
        if m.any():
            out = max(out, float((P[m] / np.median(P[m])).max()))
    return round(out, 1)

dl = np.abs(Y(r) - Y(c))
bands = []
for y in range(y0, y1, 60):
    bands.append([y, ref[y:y + 60].mean((0, 1)).round(1).tolist(), cand[y:y + 60].mean((0, 1)).round(1).tolist()])
print(json.dumps({"ref": sys.argv[1], "cand": sys.argv[2], "rows": [y0, y1], "changed_gt8": round(float((dl > 8).mean()), 3), "mean_abs": round(float(dl.mean()), 2), "lattice_ref": lattice(r), "lattice_cand": lattice(c)}))
for b in bands: print("  rows", b[0], "ref", b[1], "cand", b[2])
