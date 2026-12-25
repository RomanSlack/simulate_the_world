"""Face angle, rounding, hanging-wall sag and gullies of natural scarps.   python face.py SC.jsonl PROF.jsonl TILE.npz E0 E1 N0 N1 [...]

Model of one profile (x = 0 at the mapped trace, positive to the dropped side):
z = c - b x - H R(x - x0), R = a ramp of length H / T smoothed by a Gaussian of variance 2 k.
"""
import json
import sys

import numpy as np
from scipy.optimize import least_squares
from scipy.special import erf

from scan import sample, tile

x = np.arange(-60, 61.0)
G = lambda u, s: u * .5 * (1 + erf(u / s / 2 ** .5)) + s * np.exp(-u * u / 2 / s / s) / (2 * np.pi) ** .5
R = lambda u, L, s: (G(u + L, s) - G(u, s)) / L


def model(p):
    c, b, H, T, s, x0 = p
    return c - b * x - H * R(x - x0, max(abs(H) / T, .5), s)


Z = {}
for l in open(sys.argv[2]):
    d = json.loads(l)
    Z[d["id"], d["t"], d["e"]] = np.array(d["z"])
for a in range(3, len(sys.argv), 5):
    h, dx, e0, n0 = tile(sys.argv[a])
    b = list(map(float, sys.argv[a + 1:a + 5]))
    P, res, rough = [], [], []
    for d in map(json.loads, open(sys.argv[1])):
        if not (d["ok"] and d["gain"] > .8 and b[0] <= d["e"] < b[1] and b[2] <= d["n"] < b[3]):
            continue
        z = Z[d["id"], d["t"], d["e"]]
        q = least_squares(lambda p: model(p) - z, [z.mean(), d["b"], d["H"], .8, 3, d["x0"] + 5],
                          bounds=([-1e5, -1, .5, .2, .5, -40], [1e5, 1, 60, 1.6, 20, 40])).x
        P.append(q[1:])
        u = np.interp(np.arange(-40, 41, 10), x - q[5], z - model(q), left=np.nan, right=np.nan)
        res.append(u / q[2])
        # along the strike, half way up the face
        f, t = np.array(d["f"]), np.arange(-32, 32.0)
        mid = q[5] - q[2] / q[3] / 2
        v = sample(h, dx, e0, n0, d["e"] + f[0] * mid - f[1] * t, d["n"] + f[1] * mid + f[0] * t)
        v = v - np.polyval(np.polyfit(t, v, 3), t)
        rough.append((v.std(), 64 * 2 / max(1, np.sum(np.diff(np.sign(v)) != 0)), v.min(), q[2]))
    if len(P) < 2:
        print(b, len(P))
        continue
    P, rough = np.array(P), np.array(rough)
    print(b, len(P))
    for r in P[np.argsort(P[:, 1])]:
        print("   b %5.2f H %5.1f T %4.2f s %4.1f x0 %5.1f" % tuple(r))
    print("  median T %.2f s %.1f x0 %.1f x0/H %.2f" % (*np.median(P, 0)[2:], np.median(P[:, 4] / P[:, 1])))
    print("  residual / H at -40..40 m from the foot", np.nanmedian(np.array(res), 0).round(3).tolist())
    print("  face along strike: rms, wave, deepest", np.nanmedian(rough[:, :3], 0).round(2).tolist(), "rms/H", np.nanmedian(rough[:, 0] / rough[:, 3]).round(3))
