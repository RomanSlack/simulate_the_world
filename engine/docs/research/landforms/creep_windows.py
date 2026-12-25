"""Held-out 128 m windows for the tests in creep.rs: the coarse surface as 6 x 6 block means of 32 m, and
what the mean of both surveys says inside the middle 4 x 4. Picks by hash of the address, not by look.

    python creep_windows.py CELLS.npz COUNT
"""
import sys

import numpy as np
from creep_measure import F, N, W, down
from landform_stats import load, slopes

d = dict(np.load(sys.argv[1]))
sd = np.degrees(np.arctan(d["S"]))
gx, gy = ((d["E"] - W) // 32).astype(int), ((N - d["N"]) // 32).astype(int)
good = np.isfinite(d["lap_1"] + d["cov_16"] + d["rock"]) & (d["elev"] > 1450) & (d["rock"] < sd + 12) & (d["rock"] < 45)
test = (d["E"] // 1000 + d["N"] // 1000).astype(int) % 3 == 0
key = {}
for q in np.where(good & test)[0]:
    key.setdefault((gx[q] // 4, gy[q] // 4), []).append(q)
hs = []
for f in F:
    h, dx, e0, n0 = load(f)
    x, y = int(round(W - e0)), int(round(n0 - N))
    hs.append(h[y:y + 9984, x:x + 9984])
full = sorted((k for k, v in key.items() if len(v) == 16 and 15 < sd[v].mean() < 38), key=lambda k: (k[0] * 7919 + k[1] * 104729) % 9973)
print(len(full), "windows of soil in the test squares")
for a, b in full[:int(sys.argv[2])]:
    v = key[a, b]
    y0, x0 = (b * 4 - 1) * 32, (a * 4 - 1) * 32
    w = [h[y0:y0 + 192, x0:x0 + 192] for h in hs]
    m = (w[0] - np.nanmean(w[0]) + w[1] - np.nanmean(w[1])) / 2
    if not np.isfinite(m).all():
        continue
    c = down(m, 32)
    in2 = down(m[32:-32, 32:-32], 2)
    one = [slopes(down(x[32:-32, 32:-32], 2).astype(np.float32), 2.0) for x in w]
    print("// E", W + (a * 4 + 2) * 32, "N", N - (b * 4 + 2) * 32, "slope", round(float(sd[v].mean()), 1), "aspect", int(np.degrees(np.arctan2(np.sin(np.radians(d["aspect"][v])).mean(), np.cos(np.radians(d["aspect"][v])).mean()))) % 360,
          "surveys apart", np.round(np.abs(one[0] - one[1]).max(), 2))
    print("([" + ", ".join(f"{t:.2f}" for t in c.ravel()) + "],\n [" + ", ".join(f"{t:.1f}" for t in slopes(in2, 2.0)) + "],",
          [round(float(100 * np.sqrt(max(d[k][v].mean(), 0))), 1) for k in ("lap_1", "lap_2", "lap_4", "lap_8", "cov_8", "cov_16")], "),")
