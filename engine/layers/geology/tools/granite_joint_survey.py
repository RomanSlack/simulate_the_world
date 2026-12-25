"""Joint attitude and spacing of the Little Cottonwood stock, for src/forms/granite.rs.

Input: the USGS 1 m lidar terrain (UT StatewideNCentral 2020), north wall of Little Cottonwood
Canyon from the Gate Buttress eastward (E 435200 to 439800, N 4491000 to 4492700, UTM 12N).
1. Poles of planar facets steeper than 50 degrees, with and without the ones that lie along the
   100 m slope (sheets): density over uniform.
2. Angle between facets and the 100 m slope: how much of the rock surface is sheet.
3. On rock slabs: clefts met along a level line and down the slope, by depth.

python layers/geology/tools/granite_joint_survey.py [LIDAR.tif]
"""
import math
import sys

import numpy as np
import rasterio
from rasterio.windows import from_bounds
from scipy.ndimage import gaussian_filter

TIF = "/data/stw/raw/usgs_3dep_1m/USGS_1M_12_x43y450_UT_StatewideNCentral_2020_A20.tif"
BOX = (435200, 4491000, 439800, 4492700)


def normals(z, s):
    gy, gx = np.gradient(gaussian_filter(z, s))
    n = np.stack([-gx, gy, np.ones_like(z)], -1)  # east, north, up
    return n / np.linalg.norm(n, axis=-1, keepdims=True)


def attitude(v):
    v = v if v[2] >= 0 else -v
    return math.degrees(math.acos(min(v[2], 1))), math.degrees(math.atan2(v[0], v[1])) % 360


def peaks(v, w, name, rng, found=5):
    v = v[rng.choice(len(v), 60000, p=w / w.sum())]
    k = np.arange(4000) + 0.5
    s = np.sqrt(1 - (k / 4000) ** 2)
    a = k * math.pi * (1 + 5**0.5)
    c = np.stack([s * np.cos(a), s * np.sin(a), k / 4000], 1)
    lim = math.cos(math.radians(8))
    dens = sum((np.abs(v[i : i + 6000] @ c.T) > lim).sum(0) for i in range(0, 60000, 6000)) / (60000 * (1 - lim))
    out = []
    for i in np.argsort(-dens):
        if all(abs(c[i] @ c[j]) < math.cos(math.radians(22)) for j in out):
            out.append(i)
            print("%s: dip %.0f toward %.0f, strike %.0f, %.1f times uniform" % (name, *attitude(c[i]), (attitude(c[i])[1] - 90) % 180, dens[i]))
        if len(out) == found:
            return


with rasterio.open(sys.argv[1] if len(sys.argv) > 1 else TIF) as f:
    z = f.read(1, window=from_bounds(*BOX, f.transform)).astype(np.float64)
rng = np.random.default_rng(1)
n, big = normals(z, 1.5), normals(z, 40.0)
bend = sum(d * d for k in range(3) for d in np.gradient(n[..., k]))
steep = n[..., 2] < math.cos(math.radians(50))
flat = steep & (bend < np.quantile(bend[steep], 0.4))
off = np.degrees(np.arccos(np.clip((n * big).sum(-1), -1, 1)))
v, w = n[flat], 1 / n[flat][:, 2]
print("rock steeper than 50 deg: %.3f km2 in plan of %.1f" % (steep.sum() / 1e6, z.size / 1e6))
peaks(v, w, "all facets", rng)
m = off[flat] > 25
peaks(v[m], w[m], "facets over 25 deg off the slope", rng)
print("share of steep planar surface within 10, 15, 25 deg of the 100 m slope: %.2f %.2f %.2f" % tuple((w * (off[flat] < a)).sum() / w.sum() for a in (10, 15, 25)))
ab = np.degrees(np.arctan2(n[..., 0], n[..., 1])) % 180
h = np.histogram(ab[flat & (off > 25)], 18, (0, 180), weights=1 / n[flat & (off > 25)][:, 2])[0]
print("dip azimuth mod 180 of those, 10 deg bins, share:", np.round(h / h.sum(), 3))

# lines on slabs: rock where the 12 m slope is over 40 deg; 1 m steps along the surface
b = normals(z, 12.0)
rock = b[..., 2] < math.cos(math.radians(40))
yy, xx = np.nonzero(rock)
pick = rng.choice(len(yy), 3000)
t = np.arange(-60, 61, 1.0)
for name, level in (("along a level line", True), ("down the slope", False)):
    count, metres = {0.3: 0, 0.6: 0, 1.0: 0, 2.0: 0}, 0.0
    rms = []
    for y, x in zip(yy[pick], xx[pick]):
        e, nn, up = b[y, x]
        q = math.hypot(e, nn)
        d = (nn / q, -e / q, 0.0) if level else (e / q * up, nn / q * up, -q)
        py, px = y - t * d[1], x + t * d[0]
        if py.min() < 1 or px.min() < 1 or py.max() > z.shape[0] - 2 or px.max() > z.shape[1] - 2:
            continue
        i, j = py.astype(int), px.astype(int)
        if rock[i, j].mean() <= 0.9:
            continue
        u, w = py - i, px - j
        h = (z[i, j] * (1 - w) + z[i, j + 1] * w) * (1 - u) + (z[i + 1, j] * (1 - w) + z[i + 1, j + 1] * w) * u
        r = (h - t * d[2]) * up
        r = r - np.polyval(np.polyfit(t, r, 3), t)
        rms.append(r)
        metres += 120
        for deep in count:
            lo = np.nonzero((r[1:-1] < r[:-2]) & (r[1:-1] <= r[2:]))[0] + 1
            for i in lo:  # depth under the lower of the two shoulders within 5 m
                a = min(r[max(i - 5, 0) : i].max(), r[i + 1 : i + 6].max())
                count[deep] += a - r[i] > deep
    r = np.array(rms)
    print(name, "%d lines, %.0f m;" % (len(r), metres), "; ".join("cleft over %.1f m every %.0f m" % (k, metres / max(c, 1)) for k, c in count.items()))
    spec = np.abs(np.fft.rfft(r * np.hanning(121), axis=1)) ** 2 * 2 / (121**2 * 0.375)
    fr = np.fft.rfftfreq(121, 1.0)
    for lo, hi in ((2, 4), (4, 8), (8, 16), (16, 32)):
        s = (fr > 1 / hi) & (fr <= 1 / lo)
        print("   rms relief at wavelengths %d to %d m: %.3f m" % (lo, hi, math.sqrt(spec[:, s].sum(1).mean())))
