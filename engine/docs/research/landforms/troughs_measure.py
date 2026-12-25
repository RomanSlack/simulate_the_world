"""Is there ice-made relief of 1 to 25 m on the walls of Little Cottonwood canyon? Numbers of troughs.md.

    /root/l6/venv/bin/python troughs_measure.py USGS_1M_12_x43y450_UT_StatewideNCentral_2020_A20.tif USGS_1M_12_x44y450_...tif

64 m windows, 64 m apart. The ground of 32 m block means (Catmull-Rom between them) is subtracted first.
Height is over the thalweg of the trunk valley at the same easting. `along/up`: rms slope of the 3 to 25 m
relief along the ice (level, down-valley) over the same up the wall: over 1 for ribs and gullies, under 1
for steps, grooves and ledges that run with the valley.
"""
import sys

import numpy as np
import tifffile
from scipy.ndimage import gaussian_filter

E0, N0, W, H = 433000, 4494000, 15000, 4500


def canyon(paths):
    z = np.full((H, W), np.nan, np.float32)
    for p in paths:
        with tifffile.TiffFile(p) as t:
            tie = t.pages[0].tags["ModelTiepointTag"].value
            h = t.pages[0].asarray()
        c, r = int(round(E0 - tie[3])), int(round(tie[4] - N0))
        x, y = np.arange(W) + c, np.arange(H) + r
        x, y = np.nonzero((x >= 0) & (x < h.shape[1]))[0], np.nonzero((y >= 0) & (y < h.shape[0]))[0]
        part = h[y[0] + r:y[-1] + r + 1, x[0] + c:x[-1] + c + 1]
        old = z[y[0]:y[-1] + 1, x[0]:x[-1] + 1]
        old[:] = np.where(np.isfinite(old) | (part < -500) | (part > 9000), old, part)
    return z


def coarse(b):
    x = (np.arange(64) + .5) / 32 + 1.5
    i, w = np.floor(x).astype(int), np.zeros((64, 6))
    t = x - i
    for a, c in enumerate((-.5*t + t*t - .5*t**3, 1 - 2.5*t*t + 1.5*t**3, .5*t + 2*t*t - 1.5*t**3, -.5*t*t + .5*t**3)):
        w[np.arange(64), i - 1 + a] += c
    return w @ b @ w.T


def octaves(a):
    out = []
    for _ in range(5):
        b = a.reshape(len(a) // 2, 2, len(a) // 2, 2).mean((1, 3))
        out.append(np.sqrt(np.mean((a - b.repeat(2, 0).repeat(2, 1)) ** 2)))
        a = b
    return out


def thalweg(z):
    q = z[:H // 8 * 8, :W // 8 * 8].reshape(H // 8, 8, W // 8, 8).mean((1, 3))
    s = gaussian_filter(np.where(np.isfinite(q), q, 3000), 2)
    n = np.zeros(s.shape[1], int)
    n[150] = 200 + np.argmin(s[200:480, 150])
    for x in [*range(151, len(n)), *range(149, -1, -1)]:
        a = max(n[x - 1 if x > 150 else x + 1] - 6, 0)
        n[x] = a + np.argmin(s[a:a + 13, x])
    y = gaussian_filter(n.astype(float), 25)
    ice = np.c_[-np.ones(len(n)), np.gradient(y)]
    return gaussian_filter(s[n, np.arange(len(n))], 12), y, ice / np.hypot(*ice.T)[:, None]


z = canyon(sys.argv[1:3])
zf, yf, ice = thalweg(z)
rows = []
for y in range(64, H - 192, 64):
    for x in range(64, W - 192, 64):
        w, c = z[y:y + 192, x:x + 192].astype(float), (x + 96) // 8
        if not (434500 < E0 + x + 96 < 443000 and np.isfinite(w).all()):
            continue
        b = w.reshape(6, 32, 6, 32).mean((1, 3))
        r = w[64:128, 64:128] - coarse(b)
        g = np.hypot(b[2:4, 3].mean() - b[2:4, 2].mean(), b[2, 2:4].mean() - b[3, 2:4].mean()) / 32
        ry, rx = np.gradient(gaussian_filter(r, 1) - gaussian_filter(r, 6))
        e, n = ice[c]
        rows.append([x + 96, w[64:128, 64:128].mean() - zf[c], (y + 96) / 8 < yf[c], np.degrees(np.arctan(g)),
                     np.sqrt(np.mean((rx*e - ry*n)**2) / np.mean((rx*n + ry*e)**2)), *octaves(r)])
r = np.array(rows)
up, north, deg = r[:, 1], r[:, 2] > 0, r[:, 3]
print("slope, m over the floor: windows | octaves 1 2 4 8 16 m | along/up north, south | share with octave 1 under 0.2 m")
for a, b in ((0, 20), (30, 38), (38, 44), (44, 60)):
    for lo, hi in ((0, 60), (30, 150), (150, 350), (350, 700)):
        k = (deg >= a) & (deg < b) & (up >= lo) & (up < hi)
        if k.sum() >= 10:
            print(a, b, lo, hi, k.sum(), "|", np.median(r[k, 5:], 0).round(2), "|", *(np.exp(np.log(r[k & s, 4]).mean()).round(2) if (k & s).any() else "-" for s in (north, ~north)), "|", np.mean(r[k, 5] < .2).round(2))
