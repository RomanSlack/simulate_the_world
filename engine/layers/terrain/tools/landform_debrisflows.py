"""Finds and measures debris-flow tracks (a bed between two levees) in 1 m lidar.

    landform_debrisflows.py census TILE.tif OUT.npz

Every 8 m on ground that falls 5 to 35 degrees: the mean profile across the fall of a strip 16 m long,
tilt taken out. A pair is a low between two crests from which the ground falls again OUTSIDE, by
`drop` metres on the lower side. A gully has crests but nothing falls outside them. The control is
the same strip turned by 90 degrees: plain roughness makes as many pairs there.
Area comes from 16 m block means, filled and routed (D8), so areas near a tile's edge are too small.
"""
import heapq
import sys

import numpy as np
import scipy.ndimage as nd
import tifffile

X = np.arange(-24, 25)


def load(path):
    with tifffile.TiffFile(path) as t:
        p = t.pages[0]
        dx, tie = p.tags["ModelPixelScaleTag"].value[0], p.tags["ModelTiepointTag"].value
        h = p.asarray().astype(np.float32)
    h[(h < -500) | (h > 9000)] = np.nan
    return h, dx, tie[3], tie[4]


def route(b, dx):
    """Contributing area (m2) of block heights: priority flood, each cell drains to the one that flooded it."""
    n, m = b.shape
    done, to, order = np.zeros(n * m, bool), np.full(n * m, -1), []
    v = np.where(np.isfinite(b), b, -1e9).ravel().tolist()
    q = [(v[c], c) for c in range(n * m) if c < m or c >= n * m - m or c % m in (0, m - 1)]
    for _, c in q:
        done[c] = True
    heapq.heapify(q)
    while q:
        z, c = heapq.heappop(q)
        order.append(c)
        for d in (1, -1, m, -m, m + 1, m - 1, -m + 1, -m - 1):
            t = c + d
            if 0 <= t < n * m and not done[t]:
                done[t] = True
                to[t] = c
                heapq.heappush(q, (max(v[t], z), t))
    a = [dx * dx] * (n * m)
    for c in reversed(order):
        if to[c] >= 0:
            a[to[c]] += a[c]
    return np.array(a).reshape(n, m)


def profiles(h, y, x, dy, dx):
    """Mean over 16 m along (dy, dx) of the profile across it, tilt out."""
    p = np.zeros((len(y), len(X)), np.float32)
    for l in (-8, -4, 0, 4, 8):
        p += nd.map_coordinates(h, [y[:, None] + l * dy[:, None] + X * dx[:, None],
                                    x[:, None] + l * dx[:, None] - X * dy[:, None]], order=1, mode="nearest") / 5
    p -= p.mean(1, keepdims=True)
    return p - (p @ X / (X @ X))[:, None] * X


def pairs(p):
    """Per profile: drop outside the lower levee, its height over the bed, half width crest to crest."""
    out = np.zeros((len(p), 3), np.float32)
    mid = 24
    low = p[:, mid - 2:mid + 3].min(1)
    side = []
    for q in (p[:, mid:], p[:, mid::-1]):
        k = 2 + q[:, 2:13].argmax(1)
        c = np.take_along_axis(q, k[:, None], 1)[:, 0]
        i = np.arange(q.shape[1])
        o = np.where((i > k[:, None]) & (i <= k[:, None] + 10), q, np.inf).min(1)
        side.append((k, c - low, np.where((k > 2) & (k < 12), c - o, 0)))
    (ka, ha, da), (kb, hb, db) = side
    out[:, 0], out[:, 1], out[:, 2] = np.minimum(da, db), np.minimum(ha, hb), (ka + kb) / 2
    # The bed must be the lowest place between the crests.
    out[(low > p[:, mid - 6:mid + 7].min(1) + 1e-4) | (out[:, 1] < 0.1)] = 0
    return out


def main(path, dest):
    h, dx, e0, n0 = load(path)
    assert abs(dx - 1) < 1e-6
    n = min(h.shape) // 16 * 16
    h = h[:n, :n]
    b = h.reshape(n // 16, 16, -1, 16).mean((1, 3))
    area = route(b, 16)
    bs = nd.gaussian_filter(b, 1)
    gy, gx = np.gradient(bs, 16)
    s = np.hypot(gx, gy)
    dy, dxx = -gy / (s + 1e-9), -gx / (s + 1e-9)
    # curvature across the fall
    yy, yx = np.gradient(gy, 16)
    xy, xx = np.gradient(gx, 16)
    cur = xx * dy * dy - 2 * xy * dy * dxx + yy * dxx * dxx
    up = np.where((s > 0.84), b, -1e9)
    cliff = np.maximum(nd.maximum_filter(up, size=63) - b, 0)
    a3 = nd.maximum_filter(area, 3)
    y, x = [v.ravel() for v in np.mgrid[40:n - 40:8, 40:n - 40:8]]
    at = lambda f: f[y // 16, x // 16]
    ok = (at(s) > 0.09) & (at(s) < 0.70) & np.isfinite(at(bs)) & (at(a3) > 2500)
    y, x = y[ok], x[ok]
    if len(y) > 400_000:
        k = np.random.default_rng(1).choice(len(y), 400_000, False)
        y, x = y[k], x[k]
    r = np.nan_to_num(h, nan=0.0)
    d = [at(dy).astype(np.float32), at(dxx).astype(np.float32)]
    A, B = [], []
    for k in range(0, len(y), 40_000):
        c = slice(k, k + 40_000)
        A.append(pairs(profiles(r, y[c], x[c], d[0][c], d[1][c])))
        B.append(pairs(profiles(r, y[c], x[c], d[1][c], -d[0][c])))
    e, no = e0 + x, n0 - y
    np.savez(dest, e=e, n=no, slope=at(s), area=at(a3), curv=at(cur), cliff=at(cliff), elev=at(b),
             track=np.concatenate(A), control=np.concatenate(B), test=(e // 1000 + no // 1000) % 3 == 0)


def cut(lidar, out, places):
    """256 m windows around E,N as f32 for the test `measure` in src/landforms/debrisflows.rs."""
    seen = {}
    for p in places:
        e, n = map(int, p.split(","))
        t = f"x{e // 10000}y{n // 10000 + 1}"
        if t not in seen:
            seen[t] = load(f"{lidar}/USGS_1M_12_{t}_UT_StatewideNCentral_2020_A20.tif")
        h, _, e0, n0 = seen[t]
        x, y = int(e - e0) - 128, int(n0 - n) - 128
        w = h[y:y + 256, x:x + 256]
        assert w.shape == (256, 256) and np.isfinite(w).all(), p
        w.astype("<f4").tofile(f"{out}/{e}_{n}.f32")


def sheet(out, files):
    """Coarse, lidar, coarse + generator side by side, same light, one row per window."""
    from PIL import Image
    rows = []
    for f in files:
        c, l, g = np.fromfile(f + ".out", "<f4").reshape(3, 192, 192)
        row = []
        for h in (c, c + l, c + g):
            gy, gx = np.gradient(h.astype(np.float64))
            by, bx = np.gradient(c.astype(np.float64))
            s = np.hypot(bx, by).mean()
            # Light from the side, across the fall, 40 degrees up.
            a, b = -by.mean() / s, bx.mean() / s
            v = (.77 * (a * gx + b * gy) + .64) / np.sqrt(1 + gx * gx + gy * gy)
            row.append(np.kron(np.clip(v, 0, 1) * 255, np.ones((2, 2))))
        rows.append(np.hstack(row))
    Image.fromarray(np.vstack(rows).astype(np.uint8)).save(out, quality=82)


if __name__ == "__main__":
    if sys.argv[1] == "census":
        main(*sys.argv[2:4])
    elif sys.argv[1] == "cut":
        cut(sys.argv[2], sys.argv[3], sys.argv[4:])
    else:
        sheet(sys.argv[2], sys.argv[3:])
