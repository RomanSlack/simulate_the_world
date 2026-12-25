"""Measures gullies in 1 m lidar and in the generator (src/landforms/gullies.rs), the same way.

    landform_gullies.py find OUT              rank 256 m windows by how gullied they are, hillshade sheet
    landform_gullies.py cut OUT E,N ...       fields of chosen windows for the harness (OUT/<e>_<n>.f32)
    landform_gullies.py compare OUT           lidar against OUT/<e>_<n>.dh.f32, numbers and hillshades

The 32 m block means, interpolated by a cubic spline, stand for the level-18 surface. Everything is
measured on the rest (`h - coarse`), so the tilt of the ground does not count as relief.
"""
import glob
import json
import multiprocessing
import os
import sys

import numba
import numpy as np
import scipy.ndimage as nd
from PIL import Image

from landform_stats import load, octaves, slopes

LIDAR = "/root/l6/lidar/usgs_3dep_1m/"
TILES = ["x42y451_UT_2023SaltLakeCo_C24", "x43y450_UT_StatewideNCentral_2020_A20", "x43y451_UT_2023SaltLakeCo_C24",
         "x44y450_UT_StatewideNCentral_2020_A20"]
B, N, PAD = 32, 256, 64
FIELDS = ["elev", "gx", "gy", "along", "across", "logarea"]


def split(e, n):
    return "test" if (int(e // 1000) + int(n // 1000)) % 3 == 0 else "fit"


def d8(h, dx):
    """Steepest way down (flat index, -1 for a pit) and the cell order from high to low."""
    n, m = h.shape
    to = _d8(h, dx)
    return to.reshape(n, m), np.argsort(-h, axis=None, kind="stable")


@numba.njit(cache=True)
def _d8(h, dx):
    n, m = h.shape
    to = np.full(n * m, -1, np.int64)
    for y in range(n):
        for x in range(m):
            best = 0.0
            for a in range(-1, 2):
                for b in range(-1, 2):
                    if (a or b) and 0 <= y + a < n and 0 <= x + b < m:
                        s = (h[y, x] - h[y + a, x + b]) / (dx * np.sqrt(a * a + b * b))
                        if s > best:
                            best = s
                            to[y * m + x] = (y + a) * m + x + b
    return to


@numba.njit(cache=True)
def accumulate(to, order):
    a = np.ones(to.size)
    for c in order:
        if to[c] >= 0:
            a[to[c]] += a[c]
    return a


@numba.njit(cache=True)
def fill(h):
    """Water level of every pit (Planchon and Darboux sweeps)."""
    n, m = h.shape
    w = np.full((n, m), 1e9)
    w[0], w[-1], w[:, 0], w[:, -1] = h[0], h[-1], h[:, 0], h[:, -1]
    for it in range(60):
        moved = False
        ys = range(1, n - 1) if it % 2 == 0 else range(n - 2, 0, -1)
        for y in ys:
            for k in range(1, m - 1):
                x = k if it % 4 < 2 else m - 1 - k
                if w[y, x] > h[y, x]:
                    low = 1e9
                    for a in range(-1, 2):
                        for b in range(-1, 2):
                            low = min(low, w[y + a, x + b])
                    v = max(h[y, x], low)
                    if v < w[y, x]:
                        w[y, x] = v
                        moved = True
        if not moved:
            break
    return w


@numba.njit(cache=True)
def junctions(to, area, m, amin, step):
    """Angle in degrees between two channels, each followed `step` cells up from where they meet."""
    out = []
    n = to.size
    up = np.full((n, 2), -1, np.int64)
    for c in range(n):
        t = to[c]
        if t >= 0 and area[c] >= amin:
            if up[t, 0] < 0 or area[c] > area[up[t, 0]]:
                up[t, 1] = up[t, 0]
                up[t, 0] = c
            elif up[t, 1] < 0 or area[c] > area[up[t, 1]]:
                up[t, 1] = c
    for c in range(n):
        if up[c, 0] < 0 or up[c, 1] < 0:
            continue
        v = np.zeros((2, 2))
        ok = True
        for k in range(2):
            q = up[c, k]
            for _ in range(step - 1):
                if up[q, 0] < 0:
                    ok = False
                    break
                q = up[q, 0]
            v[k, 0] = q // m - c // m
            v[k, 1] = q % m - c % m
        if ok:
            a = (v[0] * v[1]).sum() / np.sqrt((v[0] ** 2).sum() * (v[1] ** 2).sum())
            out.append(np.degrees(np.arccos(min(1.0, max(-1.0, a)))))
    return np.array(out)


def coarse(h):
    """32 m block means and their cubic interpolation on the 1 m grid."""
    n = h.shape[0] // B
    m = h[:n * B, :n * B].reshape(n, B, n, B).mean((1, 3))
    t = (np.arange(n * B) + .5) / B - .5
    return m, nd.map_coordinates(m, np.meshgrid(t, t, indexing="ij"), order=3, mode="nearest").astype(np.float32)


def across_fall(r, gx, gy):
    """Rows of `r` straight across the mean fall, 1 m steps, from the middle of the window."""
    g = np.hypot(gx.mean(), gy.mean())
    d = np.array([-gx.mean(), -gy.mean()]) / g          # east, north
    k = int(N / 1.45 / 2)
    a, b = np.meshgrid(np.arange(-k, k), np.arange(-k, k), indexing="ij")
    e, n = d[0] * a - d[1] * b, d[1] * a + d[0] * b      # a runs down the fall, b across
    return nd.map_coordinates(r, [N / 2 - n, N / 2 + e], order=1)


def valleys(rows, prom):
    """Spacing, depth, width and the V number of the valleys that cross the rows."""
    from scipy.signal import find_peaks
    gap, dep, v = [], [], []
    for z in rows[::4]:
        p, q = find_peaks(-z, prominence=prom)
        gap += list(np.diff(p))
        dep += list(q["prominences"])
        top = find_peaks(z)[0]
        for c, d in zip(p, q["prominences"]):
            w = min([abs(t - c) for t in top if abs(z[t] - z[c]) > .6 * d] or [0])
            if w >= 4:                                   # height at half the way to the crest: V 0.5, U 0.25
                f = lambda o: (np.interp(c - o, np.arange(len(z)), z) + np.interp(c + o, np.arange(len(z)), z)) / 2 - z[c]
                if f(w) > .3 * d:
                    v.append(f(w / 2) / f(w))
    q = lambda a: float(np.median(a)) if len(a) else float("nan")
    return q(gap), q(dep), q(v), len(dep)


def numbers(h, co, gx, gy):
    """All numbers of a 256 m window; `co` is its coarse surface."""
    r = h - co
    rows = across_fall(nd.gaussian_filter(r, 1), gx, gy)
    to, order = d8(h, 1.0)
    a = accumulate(to.ravel(), order)
    j = junctions(to.ravel(), a, N, 60, 8)
    s = np.hypot(gx, gy) + 1e-6
    ry, rx = np.gradient(nd.gaussian_filter(r, 1.5))
    ry = -ry
    al, ac = (rx * gx + ry * gy) / s, (-rx * gy + ry * gx) / s
    sq = lambda v: float(np.sign(v) * np.sqrt(abs(v)))
    band = []
    for b in (1, 2, 4, 8, 16):                           # gully slope per band: across the fall beyond along it
        z = nd.gaussian_filter(r, b * .5) - nd.gaussian_filter(r, b)
        zy, zx = np.gradient(z)
        zy = -zy
        along, across = ((zx * gx + zy * gy) / s) ** 2, ((-zx * gy + zy * gx) / s) ** 2
        band.append([round(sq((across - along).mean()), 3), round(sq(along.mean()), 3)])
        if b == 8:
            k8 = (across - along).reshape(8, 32, 8, 32).mean((1, 3)).ravel()
    pit = fill(h.astype(np.float64)) - h
    sp, dep, v, cnt = valleys(rows, .25)
    c = -nd.gaussian_filter1d(rows, 2, axis=1, order=2)
    return dict(cells=[round(float(v), 4) for v in np.quantile(k8, [.25, .5, .75, .9])], band=band, slopes=[round(float(v), 1) for v in slopes(h, 1.0)], oct=[round(v, 3) for v in octaves(r)[:6]],
                aniso=round(float(np.sqrt((ac ** 2).mean() / (al ** 2).mean())), 2), gap=round(sp, 1), depth=round(dep, 2),
                per100=round(cnt / (len(rows[::4]) * rows.shape[1]) * 100, 2), V=round(v, 2),
                skew=round(float(-(c ** 3).mean() / (c ** 2).mean() ** 1.5), 2),
                junction=[round(float(x)) for x in np.quantile(j, [.25, .5, .75])] if len(j) > 3 else None,
                channel=round(float((a >= 60).mean()), 3), flow8=round(float((a >= 8).mean()), 3),
                pits=round(float((pit > .05).mean()), 4), up=round(float(pit.max()), 2))


def shade(h):
    """Light from 70 degrees beside the mean fall, so gullies show on every aspect."""
    gy, gx = np.gradient(h)
    gy = -gy
    n = np.sqrt(1 + gx ** 2 + gy ** 2)
    az, al = np.arctan2(-gx.mean(), -gy.mean()) + np.radians(70), np.radians(45)
    l = (-gx * np.sin(az) * np.cos(al) - gy * np.cos(az) * np.cos(al) + np.sin(al)) / n
    return (np.clip(l, 0, 1) * 255).astype(np.uint8)


def sheet(ims, cols, path, scale=1):
    k = ims[0].shape[0] + 4
    rows = -(-len(ims) // cols)
    s = np.full((rows * k, cols * k), 255, np.uint8)
    for i, im in enumerate(ims):
        s[i // cols * k:i // cols * k + k - 4, i % cols * k:i % cols * k + k - 4] = im
    Image.fromarray(s).resize((s.shape[1] * scale, s.shape[0] * scale)).save(path, quality=88)


def tile_files():
    t = os.environ.get("TILE")                           # one tile per process when several run side by side
    return [glob.glob(LIDAR + "*" + t + ".tif")[0] for t in (TILES if t is None else [TILES[int(t)]])]


def find(out):
    rng, every = np.random.default_rng(1), []
    for f in tile_files():
        h, dx, e0, n0 = load(f)
        for y, x in zip(rng.integers(64, h.shape[0] - 384, 700), rng.integers(64, h.shape[1] - 384, 700)):
            y, x = y // 32 * 32, x // 32 * 32
            w = h[y - 64:y + 320, x - 64:x + 320]
            if not np.isfinite(w).all():
                continue
            _, co = coarse(w)
            gy, gx = np.gradient(co)
            gy = -gy
            s = np.hypot(gx, gy) + 1e-6
            if np.median(s[64:-64, 64:-64]) < .2:
                continue
            r = nd.gaussian_filter(w - co, 2)
            ry, rx = np.gradient(r)
            ry = -ry
            al, ac = ((rx * gx + ry * gy) / s)[64:-64, 64:-64], ((-rx * gy + ry * gx) / s)[64:-64, 64:-64]
            an, st = np.sqrt((ac ** 2).mean() / (al ** 2).mean()), np.sqrt((ac ** 2).mean())
            e, n = e0 + x + 128, n0 - y - 128
            every.append((float(an * min(st, .35)), float(an), float(st), float(np.degrees(np.arctan(np.median(s)))), int(e), int(n), split(e, n), shade(w[64:-64, 64:-64])))
        print(f, len(every), flush=True)
    st, an = np.array([v[2] for v in every]), np.array([v[1] for v in every])
    print("windows", len(every), "across-fall slope of the rest p10 50 90", np.quantile(st, [.1, .5, .9]).round(3), "aniso", np.quantile(an, [.1, .5, .9]).round(2))
    every.sort(key=lambda v: -v[0])
    top = [v for v in every if v[6] == "fit"][:16] + [v for v in every if v[6] == "test"][:16]
    for i, v in enumerate(top):
        print(i, [round(x, 2) if isinstance(x, float) else x for x in v[:7]])
    sheet([v[7] for v in top], 8, out + "/find.jpg")


def cut(out, places):
    """`places` empty: 14 random windows of each split per tile, median slope over 0.4."""
    chosen, rng = places, np.random.default_rng(3)
    for f in tile_files():
        h, dx, e0, n0 = load(f)
        if not chosen:
            places, left = [], dict(fit=14, test=14)
            for y, x in rng.integers(8, h.shape[0] // 32 - 14, (900, 2)) * 32:
                e, n = int(e0 + x + 192), int(n0 - y - 192)
                w = h[y:y + 384, x:x + 384]
                if left[split(e, n)] and np.isfinite(w).all() and np.median(np.hypot(*np.gradient(nd.zoom(w, 1 / 32, order=1), 32.0))) > .4:
                    left[split(e, n)] -= 1
                    places.append((e, n))
        k = h.shape[0] // 32
        m = np.nanmean(h[:k * 32, :k * 32].reshape(k, 32, k, 32), axis=(1, 3)) if any(inside(p, e0, n0, h) for p in places) else None
        if m is None:
            continue
        m = np.where(np.isfinite(m), m, np.nanmax(m))
        to, order = d8(fill(m.astype(np.float64)) + 0 * m, 32.0)
        area = np.log2(accumulate(to.ravel(), order).reshape(k, k) * 1024)
        for e, n in places:
            if not inside((e, n), e0, n0, h):
                continue
            x, y = int(e - e0) - N // 2 - PAD, int(n0 - n) - N // 2 - PAD
            x, y = x // 32 * 32, y // 32 * 32
            w = h[y:y + N + 2 * PAD, x:x + N + 2 * PAD]
            if not np.isfinite(w).all():
                print("hole", e, n)
                continue
            _, co = coarse(w)
            gy, gx = np.gradient(co)
            gy = -gy
            s2 = gx ** 2 + gy ** 2 + 1e-6
            gyy, gxy = np.gradient(gx)[0] * -1, np.gradient(gx)[1]
            dyy = -np.gradient(gy)[0]
            along = (gx ** 2 * gxy + 2 * gx * gy * gyy + gy ** 2 * dyy) / s2
            across = (gy ** 2 * gxy - 2 * gx * gy * gyy + gx ** 2 * dyy) / s2
            t = (np.arange(w.shape[0]) + .5) / 32 - .5
            la = nd.map_coordinates(area[y // 32:y // 32 + 12, x // 32:x // 32 + 12], np.meshgrid(t, t, indexing="ij"), order=1, mode="nearest")
            c = slice(PAD, PAD + N)
            np.stack([a[c, c].astype(np.float32) for a in (co, gx, gy, along, across, la, w)]).tofile(f"{out}/{e}_{n}.f32")


def inside(p, e0, n0, h):
    return 256 < p[0] - e0 < h.shape[1] - 256 and 256 < n0 - p[1] < h.shape[0] - 256


def one(f):
    e, n = map(int, os.path.basename(f)[:-4].split("_"))
    co, gx, gy, _, _, _, w = np.fromfile(f, np.float32).reshape(7, N, N)
    d = np.fromfile(f[:-4] + ".dh.f32", np.float32).reshape(N, N)
    keep = f[:-4] + ".json"                              # the lidar's numbers do not change
    if not os.path.exists(keep):
        json.dump(numbers(w, co, gx, gy), open(keep, "w"))
    return e, n, json.load(open(keep)), numbers(co + d, co, gx, gy), [shade(w), shade(co + d), shade(co)]


def compare(out):
    ims, tot = [], {}
    warm = np.random.rand(16, 16)                        # compile once, before the processes split
    to, order = d8(warm, 1.0)
    junctions(to.ravel(), accumulate(to.ravel(), order), 16, 60, 8), fill(warm)
    with multiprocessing.Pool(4) as pool:
        for e, n, a, b, s in pool.map(one, sorted(f for f in glob.glob(out + "/*_*.f32") if not f.endswith(".dh.f32"))):
            tot.setdefault(split(e, n) + " lidar", []).append(a)
            tot.setdefault(split(e, n) + " ours ", []).append(b)
            if "-v" in sys.argv:
                print(e, n, split(e, n), "\n  lidar", json.dumps(a), "\n  ours ", json.dumps(b))
            ims += s
    for k in sorted(tot):
        print(k, len(tot[k]), {q: np.round(np.nanmean([np.array(v[q], float) for v in tot[k]], axis=0), 3).tolist() for q in tot[k][0]})
    sheet(ims[:36], 6, out + "/compare.jpg")


def law(out):
    """Gully slope per band against slope, run above, curvature and elevation, over random fit windows."""
    rng, rows = np.random.default_rng(2), []
    for f in tile_files():
        h, dx, e0, n0 = load(f)
        k = h.shape[0] // 32
        m = h[:k * 32, :k * 32].reshape(k, 32, k, 32).mean((1, 3))
        m = np.where(np.isfinite(m), m, np.nanmax(m)).astype(np.float64)
        to, order = d8(fill(m), 32.0)
        area = np.log2(accumulate(to.ravel(), order).reshape(k, k))          # log2 of cells; run = 32 m x cells
        for y, x in zip(rng.integers(2, k - 14, 500), rng.integers(2, k - 14, 500)):
            e, n = e0 + x * 32 + 192, n0 - y * 32 - 192
            w = h[y * 32:y * 32 + 384, x * 32:x * 32 + 384]
            if split(e, n) == "test" or not np.isfinite(w).all():
                continue
            _, co = coarse(w)
            gy, gx = np.gradient(co)
            gy = -gy
            s = np.hypot(gx, gy) + 1e-6
            kc = (gy ** 2 * np.gradient(gx)[1] + 2 * gx * gy * np.gradient(gx)[0] - gx ** 2 * np.gradient(gy)[0]) / s ** 2
            b8 = lambda v: v[64:-64, 64:-64].reshape(8, 32, 8, 32).mean((1, 3)).ravel()
            row = [b8(s), 2.0 ** area[y + 2:y + 10, x + 2:x + 10].ravel(), b8(kc), b8(co)]
            for b in (2, 4, 8):
                z = nd.gaussian_filter(w - co, b * .5) - nd.gaussian_filter(w - co, b)
                zy, zx = np.gradient(z)
                zy = -zy
                al, ac = ((zx * gx + zy * gy) / s) ** 2, ((-zx * gy + zy * gx) / s) ** 2
                row += [b8(ac - al), b8(al)]
            rows.append(np.array(row))
    t = np.concatenate(rows, 1)
    t = t[:, t[0] > .1]
    print("cells of 32 m:", t.shape[1])
    rms = lambda v: float(np.sign(v.mean()) * np.sqrt(abs(v.mean())))
    def table(name, v, edges, sel):
        for a, b in zip(edges[:-1], edges[1:]):
            q = sel & (v >= a) & (v < b)
            if q.sum() > 50:
                print(f"  {name} {a:g}..{b:g} n {q.sum()}: across-along, along  " + "  ".join(f"{rms(t[i][q]):.3f} {rms(t[i + 1][q]):.3f}" for i in (4, 6, 8)))
    all_, steep = t[0] > 0, (t[0] > .6) & (t[0] < .9)
    table("slope", t[0], [.1, .2, .3, .4, .5, .6, .7, .8, .9, 1.1, 1.4, 2], all_)
    table("cells above (slope .6-.9)", t[1], [1, 2, 3, 5, 9, 17, 33, 129, 1e6], steep)
    table("curvature across (slope .6-.9)", t[2], [-.1, -.02, -.01, -.005, 0, .005, .01, .02, .1], steep)
    table("elevation (slope .6-.9)", t[3], [1300, 1600, 1900, 2200, 2500, 2800, 3100, 3500], steep)
    print("  spread of band 8 m, slope .6-.9, p10..p90", np.quantile(t[8][steep], [.1, .25, .5, .75, .9]).round(4))


if __name__ == "__main__":
    os.makedirs(sys.argv[2], exist_ok=True)
    if sys.argv[1] == "find":
        find(sys.argv[2])
    elif sys.argv[1] == "law":
        law(sys.argv[2])
    elif sys.argv[1] == "cut":
        cut(sys.argv[2], [tuple(map(int, p.split(","))) for p in sys.argv[3:]])
    else:
        compare(sys.argv[2])
