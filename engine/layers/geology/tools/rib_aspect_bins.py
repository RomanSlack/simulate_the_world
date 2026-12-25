"""ADR 0120 follow-up, step 3: the bins tests/rib_aspect.rs reads, and the cell mean at other normals.

Bins: 8 directions x 3 heights x 4 slopes; lit pixels only (see rib_aspect_fit.py). The scale check asks
whether 38 m cells keep their rock when the normal is finer or coarser than the 2 m one of the fit.
Usage: python rib_aspect_bins.py pack_olympus.npz step1.npz fit.json OUT.csv
"""
import json
import sys

import numpy as np
from scipy.ndimage import gaussian_filter

pack, step1, fit, out = sys.argv[1:5]
P, S = np.load(pack), np.load(step1)
S = {k: S[k] for k in S.files}
c = np.round(json.load(open(fit))["coef"], 3)
h, f, lit, rock = S["h"], S["field"], S["lit"], S["rock"]


def kept(gx, gy, steep):
    nz = 1 / np.sqrt(1 + gx**2 + gy**2)
    so, ea, st = gy * nz, -gx * nz, steep - 0.6
    return 1 / (1 + np.exp(-(c[0] + c[1] * so + c[2] * ea + c[3] * st + c[4] * (h - 2280) / 1000 + c[5] * so * st))), so, ea


K, so, ea = kept(S["gx"], S["gy"], np.sin(np.radians(S["s5"])))
st = np.sin(np.radians(S["s5"]))
q = ((np.degrees(np.arctan2(-S["gx"], -S["gy"])) % 360 + 22.5) // 45).astype(int) % 8
b = q * 12 + np.digitize(h, (2170, 2380)) * 4 + np.digitize(S["s5"], (32, 42, 50))
n = np.bincount(b[lit], minlength=96)
m = lambda x: np.bincount(b[lit], x[lit], 96) / np.maximum(n, 1)  # noqa: E731
cols = [m(x) for x in (f, so, ea, st, h, rock.astype("f8"), f * K)]
with open(out, "w") as o:
    o.write("# direction (0 N, clockwise), height band, slope band, lit pixels (4 m2), field f, south, east, sin slope, height m, rock seen, f x kept\n")
    for i in range(96):
        if n[i] >= 250:
            o.write(f"{i//12},{i//4%3},{i%4},{n[i]}," + ",".join(f"{x[i]:.4f}" if k != 4 else f"{x[i]:.0f}" for k, x in enumerate(cols)) + "\n")
u, inv = np.unique(S["cell"], return_inverse=True)
cnt = np.bincount(inv)
big = cnt > 180
cell = lambda x: (np.bincount(inv, x) / cnt)[big]  # noqa: E731
base = cell(f * K)
d = P["d"].astype("f4") / 50
g2 = np.gradient(gaussian_filter(d, 2.0))
s5 = np.degrees(np.arctan(np.hypot(*np.gradient(gaussian_filter(d, 5.0)))))[::2, ::2]
v = (d[::2, ::2] > 0) & (s5 < 89) & (np.degrees(np.arctan(np.hypot(*g2)))[::2, ::2] > 8)
for sg in (0.5, 2.0, 5.0, 12.0):  # one normal for direction and steepness, as the shader has
    gy, gx = np.gradient(gaussian_filter(d, sg))
    gx, gy = gx[::2, ::2][v], -gy[::2, ::2][v]
    e = cell(f * kept(gx, gy, np.sqrt((gx**2 + gy**2) / (1 + gx**2 + gy**2)))[0])
    print(f"normal over {sg} m: mean {e.mean():.4f} against {base.mean():.4f}, rms by cell {((e-base)**2).mean()**.5:.4f}", flush=True)
