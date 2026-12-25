"""Fault lines for landforms/faults.rs, offsets read from the coarse surface the relief is laid on.

    python table.py faults.json TILE.npz E N SIZE_M OUT_DIR

Writes OUT_DIR/lines.txt (x y offset kt, metres from the south-west corner, a blank line between lines),
truth.f32 (lidar) and coarse.f32 (lidar smeared like a 30 m radar page: Gaussian of 10.6 m), rows run north.
"""
import json
import os
import sys

import numpy as np
from scipy.ndimage import gaussian_filter, map_coordinates
from scipy.special import erf

from scan import DIRS, tile

FACE, KT, BLUR, STEP, x = .70, 8.0, 10.6, 20.0, np.arange(-45, 46.0)
G = lambda u, s: u * .5 * (1 + erf(u / s / 2 ** .5)) + s * np.exp(-u * u / 2 / s / s) / (2 * np.pi) ** .5
s = (2 * KT + BLUR ** 2) ** .5
A = np.c_[np.ones(len(x)), x, G(x, s)]                 # height, slope, and a bend at the foot: a mountain foot is no scarp
OUT = np.eye(len(x)) - A @ np.linalg.pinv(A)           # takes the slopes above and below out
HF = [(H, f) for H in np.arange(.5, 36, .5) for f in range(-12, 13, 4)]   # traces are drawn to about 10 m
RUN = lambda H: max(H / FACE, 1)
FITS = np.array([-H * (G(x - f + RUN(H), s) - G(x - f, s)) / RUN(H) for H, f in HF]) @ OUT


def offset(z):
    z = OUT @ z
    e = np.sum((z - FITS) ** 2, 1)
    k = int(np.argmin(e))
    return HF[k] if e[k] < .7 * np.sum(z * z) else (0.0, 0)


if __name__ == "__main__":
    h, dx, e0, n0 = tile(sys.argv[2])
    E, N, S = map(float, sys.argv[3:6])
    M = 150                                            # margin, m
    c, r, m = int((E - e0 - M) / dx), int((n0 - N - S - M) / dx), int((S + 2 * M) / dx)
    h = h[r:r + m, c:c + m][::-1].astype(np.float64)    # rows north, corner at (E - M, N - M)
    ok = np.isfinite(h)
    b = gaussian_filter(np.where(ok, h, 0), BLUR / dx) / np.maximum(gaussian_filter(ok * 1.0, BLUR / dx), 1e-9)
    b[gaussian_filter(ok * 1.0, BLUR / dx) < .98] = np.nan
    os.makedirs(sys.argv[6], exist_ok=True)
    a, k = int(M / dx), int(S / dx)
    h[a:a + k, a:a + k].astype(np.float32).tofile(sys.argv[6] + "/truth.f32")
    b[a:a + k, a:a + k].astype(np.float32).tofile(sys.argv[6] + "/coarse.f32")
    lines, filled = [], np.nan_to_num(b, nan=-1e6)
    for f in json.load(open(sys.argv[1]))["features"]:
        A = f["attributes"]
        if A["FaultAge"] != "<15,000":
            continue
        for p in f["geometry"]["paths"]:
            p = np.array(p) - [E, N]
            if p[:, 0].max() < -99 or p[:, 1].max() < -99 or p[:, 0].min() > S + 99 or p[:, 1].min() > S + 99:
                continue
            l = np.r_[0, np.cumsum(np.hypot(*np.diff(p, axis=0).T))]
            t = np.linspace(0, l[-1], max(3, int(l[-1] / STEP) + 1))
            q = np.c_[np.interp(t, l, p[:, 0]), np.interp(t, l, p[:, 1])]
            g = np.gradient(q, axis=0)
            g /= np.hypot(*g.T)[:, None] + 1e-9
            side = np.c_[g[:, 1], -g[:, 0]]             # right of travel
            if np.sum(side @ np.array(DIRS.get((A["DipDirection"] or "West").strip(), (-1, 0)))) < 0:
                q, side = q[::-1], -side[::-1]
            o = []
            for v, d in zip(q, side):
                w = v + d * x[:, None]
                z = map_coordinates(filled, [(w[:, 1] + M) / dx - .5, (w[:, 0] + M) / dx - .5], order=1, cval=-1e6)
                o.append(offset(z) if z.min() > 0 else (0.0, 0))
            o, foot = np.array(o, float).T
            foot = np.array([np.median(foot[max(0, i - 3):i + 4]) for i in range(len(o))])
            q = q + side * np.convolve(np.pad(foot, 1, "edge"), [.25, .5, .25], "valid")[:, None]   # onto the foot the surface shows
            o = np.array([np.median(o[max(0, i - 2):i + 3]) for i in range(len(o))])
            o = np.convolve(np.pad(o, 1, "edge"), [.25, .5, .25], "valid")
            o = np.minimum(o, .35 * np.minimum(t, t[-1] - t))   # ends run out, no step
            lines.append((A["DipDirection"], q, o, t, g))
    # Traces side by side share one step in the coarse surface: each takes its part.
    out = open(sys.argv[6] + "/lines.txt", "w")
    for i, (name, q, o, t, g) in enumerate(lines):
        n = np.ones(len(q))
        for k, (_, q2, o2, _, g2) in enumerate(lines):
            if k != i:
                d = np.hypot(*(q[:, None] - q2).transpose(2, 0, 1))
                j = d.argmin(1)
                n += (d.min(1) < 28) & (o2[j] > 0) & (np.sum(g * g2[j], 1) > .5)
        o = np.convolve(np.pad(o / n, 1, "edge"), [.25, .5, .25], "valid")
        o = np.minimum(o, .35 * np.minimum(t, t[-1] - t))   # ends run out, no step
        if o.max() > 0:
            print(name, len(q), o.max().round(1), end="; ")
        for v, H in zip(q, o):
            out.write("%.2f %.2f %.2f %.1f\n" % (*v, H, KT))
        out.write("\n")
    print()
