"""How much to add: local power that lidar has and GLO-30 lacks, against local slope and GLO-30's own relief.
Fit windows only.   python amount.py g19.npz"""
import sys
import numpy as np
from residual import mosaic, smooth, grad, split

T, G, o = mosaic(np.load(sys.argv[1]))
ok = np.isfinite(T)
t, g = np.where(ok, T, 0), np.where(ok, G, 0)
safe = smooth(ok.astype(float), 6) > .9999
b = smooth(g, 3); s = np.hypot(*grad(b))
band = lambda h, a, c: smooth(h, a) - smooth(h, c)
fit = np.zeros(ok.shape, bool)
for y in range(0, ok.shape[0], 64):
    for x in range(0, ok.shape[1], 64):
        if ok[y, x]:
            fit[y:y + 64, x:x + 64] = split(o, y, x, 64)[0] == "fit"
use = fit & safe
R = smooth(band(g, 3, 6) ** 2, 6) ** .5  # GLO-30's own relief at about 150 to 400 m
P = (smooth((t - smooth(t, 1.2)) ** 2, 4) - smooth((g - smooth(g, 1.2)) ** 2, 4), smooth(band(t, 1.2, 3) ** 2, 4) - smooth(band(g, 1.2, 3) ** 2, 4))
q = smooth(s, 4)
for name, p in zip(("fine", "coarse"), P):
    print(name, "added power (RMS m) by slope (rows) and own relief (columns)")
    se, re = np.tan(np.radians([0, 5, 8, 12, 17, 22, 26, 30, 34, 40, 60])), [0, .5, 1, 1.5, 2.2, 3.2, 5, 20]
    for a, c in zip(se, se[1:]):
        row = []
        for d, e in zip(re, re[1:]):
            w = use & (q >= a) & (q < c) & (R >= d) & (R < e)
            row.append("%5.2f/%-3d" % (np.sign(p[w].mean()) * abs(p[w].mean()) ** .5, w.sum() // 1000) if w.sum() > 2000 else "    .    ")
        w = use & (q >= a) & (q < c)
        print("%4.0f-%2.0f deg" % (np.degrees(np.arctan(a)), np.degrees(np.arctan(c))), " ".join(row), "| all %.2f" % (np.sign(p[w].mean()) * abs(p[w].mean()) ** .5))
