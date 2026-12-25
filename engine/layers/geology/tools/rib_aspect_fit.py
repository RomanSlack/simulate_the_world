"""ADR 0120 follow-up, step 2: how much of the 2018 north share is shadow, and the fit of the kept share.

Pixels dark in the August 2018 image read as green, so the fit uses lit pixels only and the table gives
an upper bound beside them. (The July 2016 image is no judge: 68 % agreement where both are lit.)
kept(direction, slope, height) = rock seen / rock the field (v21q) says, one logistic function.
Usage: python rib_aspect_fit.py pack_olympus.npz step1.npz OUT.json
"""
import json
import sys

import numpy as np
from scipy.ndimage import gaussian_filter
from scipy.optimize import minimize

pack, step1, out = sys.argv[1:4]
P, S = np.load(pack), np.load(step1)
at = np.s_[::2, ::2]
d = P["d"].astype("f4") / 50
gy, gx = np.gradient(gaussian_filter(d, 2.0))
slope = np.degrees(np.arctan(np.hypot(gx, gy)))[at]
a, b = np.gradient(gaussian_filter(d, 5.0))
s5 = np.degrees(np.arctan(np.hypot(a, b)))[at]
rough = gaussian_filter((d - gaussian_filter(d, 3.0)) ** 2, 3.0)[at] ** 0.5
v = (d[at] > 0) & (s5 < 89) & (slope > 8)
S = {k: S[k] for k in S.files}
if v.sum() != len(S["h"]):  # step 1 also dropped pixels outside the field
    sys.exit(f"pixel sets differ: {v.sum()} {len(S['h'])}")
form = (rough[v] > 0.35) | (S["s5"] > 38)
canopy = np.maximum(P["c"][at][v], 0) / 20.0
known, best = S["lit"], S["rock"]
# upper bound: every shadowed pixel that is steep or rough and has no canopy is rock
upper = np.where(known, best, form & (canopy < 0.5))
print(f"dark in 2018 {1-known.mean():.3f}")
q = ((np.degrees(np.arctan2(-S["gx"], -S["gy"])) % 360 + 22.5) // 45).astype(int) % 8
A = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"]
bands = ((0, 2170), (2170, 2380), (2380, 9999))
h, f, s = S["h"], S["field"], S["s5"]

# kept share: logistic in the terrain normal's south and east parts (they vanish on flat ground, so
# no direction is singular), its steepness and the height
nz = 1 / np.sqrt(1 + S["gx"] ** 2 + S["gy"] ** 2)
south, east = S["gy"] * nz, -S["gx"] * nz
steep = np.sin(np.radians(s))
hk = (h - 2280) / 1000
X = np.stack([np.ones_like(h), south, east, steep - 0.6, hk, south * (steep - 0.6)], 1).astype("f8")
k = np.random.default_rng(0).choice(len(h), 60000, False)
k = k[known[k]]
sig = lambda z: 1 / (1 + np.exp(-z))  # noqa: E731


def loss(c):
    p = np.clip(f[k] * sig(X[k] @ c), 1e-4, 1 - 1e-4)
    return -np.where(best[k], np.log(p), np.log(1 - p)).mean()


c = minimize(loss, np.zeros(6), method="BFGS").x
K = sig(X @ c)
new = f * K
# today's rule (ADR 0120): 0.40 below the line, whole rock from 50 deg; without its noise
sm = lambda a, b, x: (lambda t: t * t * (3 - 2 * t))(np.clip((x - a) / (b - a), 0, 1))  # noqa: E731
scrub = 1 - sm(2170, 2380, h)
bare = 1 - sm(0.64, 0.85, nz)
old = f * (1 - 0.6 * scrub + 0.6 * scrub * bare * scrub)
print("coefficients 1, south, east, sin(slope)-0.6, (h-2280)/1000, south*(sin-0.6):", c.round(3).tolist())
rows = []


def row(name, m):
    if m.sum() < 250:
        return
    kn = m & known
    e = [float(x) for x in (m.sum() * 4 / 1e4, best[m].mean(), best[kn].mean(), upper[m].mean(), 1 - known[m].mean(), f[m].mean(), old[m].mean(), new[m].mean())]
    rows.append([name] + [round(x, 4) for x in e])
    print(f"{name:14s} {e[0]:6.1f} ha all {100*e[1]:5.1f} lit {100*e[2]:5.1f} upper {100*e[3]:5.1f} dark {100*e[4]:3.0f} | field {100*e[5]:5.1f} T9 {100*e[6]:5.1f} fit {100*e[7]:5.1f}")


row("all", np.ones(len(h), bool))
for i in range(8):
    row(A[i], q == i)
for i in range(8):
    for lo, hi in bands:
        row(f"{A[i]} {lo}-{hi}", (q == i) & (h >= lo) & (h < hi))
for nm, qs in (("N", (7, 0, 1)), ("E", (2,)), ("S", (3, 4, 5)), ("W", (6,))):
    for lo, hi in ((8, 32), (32, 42), (42, 50), (50, 89)):
        row(f"{nm} slope {lo}-{hi}", np.isin(q, qs) & (s >= lo) & (s < hi))
# 38 m cells at least half inside
u, inv = np.unique(S["cell"], return_inverse=True)
cnt = np.bincount(inv, known)
big = cnt > 180
mean = lambda x: (np.bincount(inv, x * known) / np.maximum(cnt, 1))[big]  # noqa: E731
t = mean(best.astype("f8"))
cells = {}
for nm, x in (("field", f), ("T9", old), ("fit", new)):
    e = mean(x) - t
    cells[nm] = [round(float(x), 4) for x in (e.mean(), (e**2).mean() ** 0.5, np.corrcoef(mean(x), t)[0, 1])]
    print(f"{big.sum()} cells of 38 m, {nm}: bias {cells[nm][0]:+.3f} rms {cells[nm][1]:.3f} r {cells[nm][2]:.3f}")
json.dump(dict(coef=c.tolist(), rows=rows, cells=cells), open(out, "w"))
