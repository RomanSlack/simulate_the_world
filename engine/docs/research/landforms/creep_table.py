"""Tables from creep_measure.py: relief per octave against slope, aspect and curvature."""
import sys

import numpy as np

d = dict(np.load(sys.argv[1]))
O = (1, 2, 4, 8, 16)
test = (d["E"] // 1000 + d["N"] // 1000).astype(int) % 3 == 0
sd = np.degrees(np.arctan(d["S"]))
ok = np.isfinite(sum(d[f"cov_{q}"] for q in O) + d["across"] + d["along"] + d["rock"]) & (d["elev"] > 1450)
soil = ok & (d["rock"] < sd + 12) & (d["rock"] < 45)
print("cells", ok.sum(), "soil", soil.sum(), "of them test", (soil & test).sum())
cm = lambda x: np.round(100 * np.sqrt(np.maximum(x, 0)), 1)


def row(name, m):
    if m.sum() >= 30:
        c, v, w = (np.array([d[f"{k}_{q}"][m] for q in O]) for k in ("cov", "v13", "v23"))
        print(f"{name:22s}{m.sum():6d} median", cm(np.median(c, 1)), "mean", cm(c.mean(1)),
              "noise 13", cm(np.median(v - c, 1)), "23", cm(np.median(w - c, 1)))


for lo in range(0, 45, 5):
    row(f"slope {lo}", soil & (sd >= lo) & (sd < lo + 5))
s = soil & (sd >= 20) & (sd < 38)
for a in range(0, 360, 45):
    row(f"aspect {a}", s & (np.abs((d["aspect"] - a + 180) % 360 - 180) < 22.5))
for k in ("across", "along"):
    for lo, hi in ((-1, -.01), (-.01, -.004), (-.004, 0), (0, .004), (.004, .01), (.01, 1)):
        row(f"{k} {lo}..{hi}", s & (d[k] >= lo) & (d[k] < hi))
for lo in range(1400, 3000, 250):
    row(f"elev {lo}", s & (d["elev"] >= lo) & (d["elev"] < lo + 250))
print("gradient variance across over down the fall, and skewness, at 2, 4, 8 m")
for lo in range(10, 40, 5):
    m = soil & (sd >= lo) & (sd < lo + 5)
    if m.sum() > 30:
        print(lo, [round(float(d[f"ga_{b}"][m].mean() / d[f"gd_{b}"][m].mean()), 2) for b in O[1:4]],
              [round(float(d[f"m3_{b}"][m].mean() / d[f"m2_{b}"][m].mean() ** 1.5), 2) for b in O[1:4]])
