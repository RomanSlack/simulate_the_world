#!/usr/bin/env python3
"""Closed Gambel oak as brute force has it (spike S14's baked table, every leaf path traced), in the light and view of
agree.cpp, scaled so that nadir at the NEON flight's sun (zenith 42.5) is the canopy level the engine uses.
Usage: reference.py $STW_DATA/spikes/s14/material-v2.bin VIEW_DOWN SLOPE"""
import sys
import numpy as np
m = np.fromfile(sys.argv[1], "<f4").reshape(-1, 3)
psi, slope = (np.radians(float(a)) for a in sys.argv[2:4])
T = [0, 20, 35, 50, 60, 70, 78, 85, 89]; X = [0, .5, 1, 2, 4, 8, 16, 32, 60, 90, 130, 180]
w = np.array([.2126, .7152, .0722]); base = 9 * 972  # oak, full cover
def ax(v, g):
    i = min(max(np.searchsorted(g, v) - 1, 0), len(g) - 2); return i, min(max((v - g[i]) / (g[i + 1] - g[i]), 0), 1)
def R(ts, tv, xi):
    a, b, c = ax(ts, T), ax(tv, T), ax(xi, X); r = 0
    for i in (0, 1):
        for j in (0, 1):
            for k in (0, 1):
                r = r + abs(1 - i - a[1]) * abs(1 - j - b[1]) * abs(1 - k - c[1]) * m[base + ((a[0] + i) * 9 + b[0] + j) * 12 + c[0] + k]
    return r
def sky(tv):
    j, f = ax(tv, T); return m[9720 + 9 * 9 + j] * (1 - f) + m[9720 + 9 * 9 + j + 1] * f
scale = 0.0407 / float(R(42.5, 0, 42.5) @ w)
n = np.array([-np.sin(slope), np.cos(slope)]); v = np.array([-np.cos(psi), np.sin(psi)])  # (east, up); the slope faces west
deg = lambda c: np.degrees(np.arccos(np.clip(c, -1, 1)))
print("reference scale %.3f" % scale)
for el in (20, 45, 65):
    for side in ("behind", "front"):
        e = np.radians(el); l = np.array([(-1 if side == "behind" else 1) * np.cos(e), np.sin(e)])
        tint = np.array([1, .96, .90]); sun = tint * 1.35 * np.exp(-np.array([.13, .19, .30]) / np.sin(e)); s = tint * np.array([.055, .085, .15]) * (1 + .35 * np.sin(e))
        c = max(l @ n, 0); r = (R(deg(l @ n), deg(v @ n), deg(l @ v)) * sun * c + sky(deg(v @ n)) * s * (.6 + .4 * n[1])) / (sun * np.sin(e) + s) * scale
        print("ref,closed,%d,%s,Y %.4f,rg %.2f,bg %.2f" % (el, side, r @ w, r[0] / r[1], r[2] / r[1]))
