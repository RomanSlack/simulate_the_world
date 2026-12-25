"""Clumping of the tree map against the 1 m lidar (ADR 0166).

  python groups.py DUMP [DUMP...]     DUMP: a file stw wrote with STW_TREE_DUMP=FILE

Draws every tree of the dump as a bullet-shaped crown on the six Olympus lidar tiles and prints the
same statistics for both canopies: cover above 3 m, tops per hectare, nearest neighbour ratio
(Clark and Evans 1954: 1 random, under 1 clumped), pair correlation in 2 to 5 and 5 to 15 m, share of
tops alone and in connected crowns of 3 and more, spread of cover between 9 m and 36 m squares, height
quantiles, and the correlation of 36 m and 9 m cover with the lidar's.
"""
import os, sys
import numpy as np
from pyproj import Transformer
from scipy import ndimage as nd
from scipy.spatial import cKDTree

D = os.environ.get("STW_DATA", "/data/stw") + "/derived/geology/lidar_canopy/v2/chm1m/"
TILES = ["433_4501", "434_4500", "434_4501", "435_4500", "435_4501"]
M = 1044
REC = np.dtype([("lat", "<f8"), ("lon", "<f8"), ("h", "<f4"), ("r", "<f4"), ("s", "<u4")])


def draw(t, x0, y1):
    c = np.zeros((M, M), np.float32)
    x, y = t[0] - x0, y1 - t[1]
    for x, y, h, r in zip(x, y, t[2], t[3]):
        k = int(r + 2)
        if not (-k < x < M + k and -k < y < M + k):
            continue
        xs, ys = (np.arange(max(0, int(v) - k), min(M, int(v) + k + 1)) for v in (x, y))
        d = np.hypot(xs[None] + 0.5 - x, ys[:, None] + 0.5 - y) / r
        s = np.s_[ys[0]:ys[-1] + 1, xs[0]:xs[-1] + 1] if len(xs) and len(ys) else None
        if s:
            c[s] = np.maximum(c[s], np.where(d <= 1, h * (1 - 0.75 * d**1.6), 0))
    return c


def stats(name, c, ref=None):
    can = c >= 3
    lab, n = nd.label(can, np.ones((3, 3)))
    s = nd.gaussian_filter(c, 0.8)
    y, x = np.nonzero((s >= nd.maximum_filter(s, 5)) & (c >= 4))
    p = np.c_[x, y].astype(float)
    dens, t = len(p) / c.size, cKDTree(p)
    ce = t.query(p, 2)[0][:, 1].mean() * 2 * np.sqrt(dens)
    k = [t.count_neighbors(t, r) for r in (2, 5, 15)]
    g = [(b - a) / (len(p) * dens * np.pi * (r2**2 - r1**2)) for a, b, r1, r2 in ((k[0], k[1], 2, 5), (k[1], k[2], 5, 15))]
    m = np.bincount(lab[y, x], minlength=n + 1)[1:]
    b = lambda v, q: v[: M // q * q, : M // q * q].reshape(M // q, q, M // q, q).mean((1, 3))
    c9, c36 = b(can, 9), b(can, 36)
    line = f"{name:9s} cover {can.mean():.3f} tops/ha {dens * 1e4:4.0f} NN {ce:.2f} g {g[0]:.2f} {g[1]:.2f} alone {m[m == 1].sum() / len(p):.2f} 3+ {m[m > 2].sum() / len(p):.2f} sd9 {c9.std():.2f} sd36 {c36.std():.2f} h {np.round(np.quantile(c[y, x], [.1, .5, .9, .99]), 1)}"
    if ref is not None:
        line += f" r36 {np.corrcoef(c36.ravel(), ref[1].ravel())[0, 1]:.2f} r9 {np.corrcoef(c9.ravel(), ref[0].ravel())[0, 1]:.2f}"
    print(line)
    return c9, c36


if __name__ == "__main__":
    utm = Transformer.from_crs(4326, 26912, always_xy=True)
    trees = []
    for f in sys.argv[1:]:
        t = np.fromfile(f, REC)
        t = t[(t["s"] < 4)]
        x, y = utm.transform(t["lon"], t["lat"])
        trees.append((x, y, t["h"], t["r"]))
    for n in TILES:
        z = np.load(D + n + ".npz")
        x0, y1 = int(z["ux0"]), int(z["uy1"])
        print(n)
        ref = stats("lidar", np.nan_to_num(z["can"][:M, :M].astype(np.float32)))
        for f, t in zip(sys.argv[1:], trees):
            k = (t[0] > x0 - 6) & (t[0] < x0 + M + 6) & (t[1] < y1 + 6) & (t[1] > y1 - M - 6)
            stats(os.path.basename(f)[:9], draw([v[k] for v in t], x0, y1), ref)
