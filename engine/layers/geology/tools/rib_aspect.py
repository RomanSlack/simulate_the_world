"""ADR 0120 follow-up: rock share by slope direction, height and slope on Olympus (runs on the pod).

Compares, on the same 1 m ground (UTM 12N E 433-436 km, N 4500-4502 km, 600 ha):
  image  rock seen in the 1 m August 2018 image and lidar, scout-coverpattern's classes
         (NDVI < 0.10 and rough > 0.35 m or steeper than 38 deg), all pixels
  lit    the same without pixels in dark shadow (which read as green, a third of the north slopes)
  field  f of the rock field v21q (level 18, 38 m), bilinear between cell centres
Usage: python rib_aspect.py <scout-coverpattern pack_olympus.npz> <rock field dir> OUT.json
"""
import json
import struct
import sys

import numpy as np

src, rock_dir, out = sys.argv[1:4]
from scipy.ndimage import gaussian_filter, map_coordinates  # noqa: E402

STEP = 2  # classes at 1 m as in scout-coverpattern (lib.py, B.py), counted at every second metre
P = np.load(src)
d = P["d"].astype("f4") / 50
at = np.s_[::STEP, ::STEP]
gy, gx = np.gradient(gaussian_filter(d, 2.0))
gx, gy = gx[at], -gy[at]  # east, north
slope, asp = np.degrees(np.arctan(np.hypot(gx, gy))), np.degrees(np.arctan2(-gx, -gy)) % 360
a, b = np.gradient(gaussian_filter(d, 5.0))
s5 = np.degrees(np.arctan(np.hypot(a[at], b[at])))
rough = gaussian_filter((d - gaussian_filter(d, 3.0)) ** 2, 3.0)[at] ** 0.5
r8, g8, b8, n8 = P["h"][(slice(None),) + at].astype("f4")
rock = ((n8 - r8) / (n8 + r8 + 1) < 0.10) & ((rough > 0.35) | (s5 > 38))
lit = (r8 + g8 + b8) / 3 >= 40
d = d[at]
H, W = d.shape
v = (d > 0) & (s5 < 89) & (slope > 8)


def utm12_latlon(e, n):
    """Inverse transverse Mercator (Krueger series to n^3, below 1 mm here)."""
    a, f = 6378137.0, 1 / 298.257223563
    t = f / (2 - f)
    A = a / (1 + t) * (1 + t * t / 4 + t**4 / 64)
    b = [t / 2 - 2 / 3 * t**2 + 37 / 96 * t**3, t**2 / 48 + t**3 / 15, 17 / 480 * t**3]
    d = [2 * t - 2 / 3 * t**2 - 2 * t**3, 7 / 3 * t**2 - 8 / 5 * t**3, 56 / 15 * t**3]
    xi, et = n / (0.9996 * A), (e - 5e5) / (0.9996 * A)
    x = xi - sum(b[k] * np.sin(2 * (k + 1) * xi) * np.cosh(2 * (k + 1) * et) for k in range(3))
    y = et - sum(b[k] * np.cos(2 * (k + 1) * xi) * np.sinh(2 * (k + 1) * et) for k in range(3))
    c = np.arcsin(np.sin(x) / np.cosh(y))
    return c + sum(d[k] * np.sin(2 * (k + 1) * c) for k in range(3)), np.radians(-111.0) + np.arctan2(np.sinh(y), np.cos(x))


ys, xs = np.mgrid[0:H, 0:W]
la, lo = utm12_latlon(433000 + STEP * xs + 0.5, 4502000 - STEP * ys - 0.5)
x, y, z = np.cos(la) * np.cos(lo), np.cos(la) * np.sin(lo), np.sin(la)
st = lambda u: np.where(u >= 0, 0.5 * np.sqrt(1 + 3 * np.abs(u)), 1 - 0.5 * np.sqrt(1 + 3 * np.abs(u)))  # noqa: E731
i, j = st(z / y) * 2**18, st(-x / y) * 2**18  # face 4

b = open(f"{rock_dir}/R18.pages", "rb").read()
n = struct.unpack_from("<I", b, 12)[0]
keys = np.frombuffer(b, "<u4", 3 * n, 20).reshape(n, 3)
assert (keys[:, 0] == 4).all()
cells = np.frombuffer(b, "<u4", n * 4096, 20 + 12 * n).reshape(n, 64, 64)
i0, j0 = int(i.min()) - 1, int(j.min()) - 1
grid = np.zeros((int(j.max()) + 3 - j0, int(i.max()) + 3 - i0), "u4")
have = np.zeros(grid.shape, bool)
look = {(int(k[1]), int(k[2])): s for s, k in enumerate(keys)}
for r in range(grid.shape[0]):
    for c in range(grid.shape[1]):
        ci, cj = i0 + c, j0 + r
        s = look.get((ci >> 6, cj >> 6))
        if s is not None:
            grid[r, c] = cells[s, cj & 63, ci & 63]
            have[r, c] = True
f = (grid & 255) / 255.0
cx, cy = i.astype(int) - i0, j.astype(int) - j0
v &= have[cy, cx]
field = map_coordinates(f, [j - j0 - 0.5, i - i0 - 0.5], order=1)
rest1 = (grid[cy, cx] >> 31) == 1
cell_id = cy * grid.shape[1] + cx
h = d - 16.3  # NAVD88 to ellipsoid, as the engine's line uses
q = ((asp + 22.5) // 45).astype(int) % 8
A = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"]
rows = []


def row(kind, name, s):
    s = s & v
    k = int(s.sum())
    if k < 250:
        return
    sl = s & lit
    cnt = np.bincount(cell_id[s], minlength=1)
    r = dict(kind=kind, name=name, ha=round(k * STEP**2 / 1e4, 1), cells=int((cnt > 0).sum()), cells_half=int((cnt > 180).sum()),
             image=round(float(rock[s].mean()), 4), lit=round(float(rock[sl].mean()), 4), dark=round(1 - sl.sum() / k, 3),
             field=round(float(field[s].mean()), 4), rest1=round(float(rest1[s].mean()), 3), slope=round(float(s5[s].mean()), 1))
    rows.append(r)
    print(f"{kind:9s} {name:16s} {r['ha']:6.1f} ha cells {r['cells']:5d} (half {r['cells_half']:4d}) image {100*r['image']:5.1f} "
          f"lit {100*r['lit']:5.1f} dark {100*r['dark']:4.0f} field {100*r['field']:5.1f} rest1 {100*r['rest1']:3.0f} slope {r['slope']}", flush=True)


bands = ((0, 2170), (2170, 2380), (2380, 9999))
slopes = ((8, 32), (32, 42), (42, 50), (50, 89))
row("all", "all", v)
for a in range(8):
    row("dir", A[a], q == a)
for lo_, hi in bands:
    row("height", f"{lo_}-{hi}", (h >= lo_) & (h < hi))
    for a in range(8):
        row("dir_h", f"{A[a]} {lo_}-{hi}", (q == a) & (h >= lo_) & (h < hi))
for lo_, hi in slopes:
    for nm, qs in (("N", (7, 0, 1)), ("E", (2,)), ("S", (3, 4, 5)), ("W", (6,))):
        row("slope_dir", f"{nm} {lo_}-{hi}", np.isin(q, qs) & (s5 >= lo_) & (s5 < hi))
np.savez(out.replace(".json", ".npz"), h=h[v].astype("f4"), gx=gx[v], gy=gy[v], s5=s5[v].astype("f4"), rock=rock[v], lit=lit[v], field=field[v].astype("f4"), cell=cell_id[v], rest1=rest1[v])
json.dump(rows, open(out, "w"), indent=0)
