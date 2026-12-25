"""Blind picture test of a landform generator (lane check-looks): lidar, coarse surface, coarse + generator.

    python look.py find FORM.rs BED [SEED]         windows where the generator's own weight is high
    python look.py auto FORM.rs BED [SEED]         both: the first place drawn from `test` and from `fit`
    python look.py blind FORM.rs BED E N [...]     one sheet per place, three panels in random order

BED is the rock where a cell is bare (quartzite, granite, ...); soil kinds follow landforms/fields.rs.
Fields are made from the lidar itself on real level-19 cells, with the definitions of fields.rs; there is
no geology map here, so bare rock is the guess from slope. The coarse surface is a cubic spline through
the lidar's level-18 means. Keys go to keys/, never to the screen.
"""
import glob
import hashlib
import heapq
import os
import pickle
import re
import subprocess
import sys

import numba
import numpy as np
import tifffile
from PIL import Image, ImageDraw
from scipy import ndimage

HERE = os.path.dirname(os.path.abspath(__file__))
W = "/root/l6/check-looks"
KINDS = "quartzite granite limestone shale till colluvium alluvium lakebeds playa sand".split()
C19 = 8192.0


def index():
    out = []
    for p in sorted(glob.glob("/root/l6/lidar/*/*.tif")):
        with tifffile.TiffFile(p) as t:
            g = t.pages[0]
            dx, m = g.tags["ModelPixelScaleTag"].value[0], g.tags["ModelTiepointTag"].value
            out.append((p, g.shape, round(dx, 3), m[3], m[4]))
    # newest valley survey first, then statewide, then 2013
    return sorted(out, key=lambda r: (r[2], "2013" in r[0], "2020" in r[0]))


def load(p):
    c = f"{W}/cache/{os.path.basename(p)}.npy"
    if not os.path.exists(c):
        os.makedirs(f"{W}/cache", exist_ok=True)
        h = tifffile.imread(p).astype(np.float32)
        h[(h < -500) | (h > 9000)] = np.nan
        np.save(c, h)
    return np.load(c, mmap_mode="r")


def crop(r, e, n, half):
    """Square window of file r, NaN outside."""
    p, sh, dx, e0, n0 = r
    k = int(round(2 * half / dx))
    x, y = int(round((e - half - e0) / dx)), int(round((n0 - n - half) / dx))
    out = np.full((k, k), np.nan, np.float32)
    a, b, c, d = max(x, 0), max(y, 0), min(x + k, sh[1]), min(y + k, sh[0])
    if c > a and d > b:
        out[b - y:d - y, a - x:c - x] = load(p)[b:d, a:c]
    return out


# ---- addresses: the same mapping as fields.rs `normal` and `metric`
def address(e, n):
    lat = np.radians(n / 0.9996 / 111132.95 + 0.0)  # near enough: the place only seeds the hash
    for _ in range(6):
        m = 111132.95 * np.degrees(lat) - 16038.5 * np.sin(2 * lat) + 16.8 * np.sin(4 * lat)
        lat += (n / 0.9996 - m) / 6.36e6
    lon = np.radians(-111 + (e - 5e5) / 0.9996 / (111412.84 * np.cos(lat) - 93.5 * np.cos(3 * lat)))
    v = np.array([np.cos(lat) * np.cos(lon), np.cos(lat) * np.sin(lon), np.sin(lat)])
    f = {(0, 1): 0, (1, 1): 1, (2, 1): 2, (0, -1): 3, (1, -1): 4, (2, -1): 5}[int(np.argmax(abs(v))), int(np.sign(v[np.argmax(abs(v))]))]
    x, y, z = v
    u, w = {0: (y / x, z / x), 1: (-x / y, z / y), 2: (-x / z, -y / z), 3: (z / x, y / x), 4: (z / y, -x / y), 5: (-y / z, -x / z)}[f]
    st = lambda t: 0.5 * np.sqrt(1 + 3 * t) if t >= 0 else 1 - 0.5 * np.sqrt(1 - 3 * t)
    i, j = st(u) * 2**32, st(w) * 2**32
    assert np.allclose(normal(f, i, j), v, atol=1e-9)
    return f, i, j


def normal(f, i, j):
    def uv(x):
        s = x / 2**32
        return (4 * s * s - 1) / 3 if s >= .5 else (1 - 4 * (1 - s)**2) / 3
    u, v = uv(i), uv(j)
    a = 1 / np.sqrt(1 + u * u + v * v)
    b, c = u * a, v * a
    return np.array([[a, b, c], [-b, a, c], [-b, -c, a], [-a, -c, -b], [c, -a, -b], [c, b, -a]][f])


def metric18(f, i, j):
    n = normal(f, i, j)
    r = np.hypot(n[0], n[1])
    e, b = np.array([-n[1] / r, n[0] / r, 0]), np.array([-n[2] * n[0] / r, -n[2] * n[1] / r, r])
    w = 1 - 0.00669437999014 * n[2]**2
    pv, me = 6378137 / np.sqrt(w), 6378137 * (1 - 0.00669437999014) / w**1.5
    c = 16384.0
    s = lambda p, q: [np.dot(p - q, e) * pv / 2, np.dot(p - q, b) * me / 2]
    return np.array([s(normal(f, i + c, j), normal(f, i - c, j)), s(normal(f, i, j + c), normal(f, i, j - c))])


@numba.njit(cache=True)
def drain(h, dx, dy, cell):
    n, m = h.shape
    N = n * m
    di = np.array([1, -1, 0, 0, 1, 1, -1, -1]); dj = np.array([0, 0, 1, -1, 1, -1, 1, -1])
    q = np.hypot(dx, dy)
    L = np.array([dx, dx, dy, dy, q, q, q, q])
    z = np.full(N, 1e30)
    heap = [(0.0, 0)]; heap.pop()
    for c in range(N):
        y, x = c // m, c % m
        if x == 0 or y == 0 or x == m - 1 or y == n - 1:
            z[c] = h[y, x]; heapq.heappush(heap, (z[c], c))
    order = np.empty(N, np.int64); k = 0
    while heap:
        zc, c = heapq.heappop(heap)
        order[k] = c; k += 1
        y, x = c // m, c % m
        for t in range(8):
            a, b = x + di[t], y + dj[t]
            if 0 <= a < m and 0 <= b < n and z[b * m + a] == 1e30:
                z[b * m + a] = max(h[b, a], zc + 1e-4); heapq.heappush(heap, (z[b * m + a], b * m + a))
    area = np.full(N, cell); base = np.zeros(N)
    lo, hi = np.log2(3e4), np.log2(3e5)
    s = np.zeros(8)
    for back in (True, False):
        for o in range(N):
            c = order[N - 1 - o] if back else order[o]
            y, x = c // m, c % m
            tot = 0.0
            for t in range(8):
                a, b = x + di[t], y + dj[t]
                s[t] = 0
                if 0 <= a < m and 0 <= b < n and z[b * m + a] < z[c]:
                    s[t] = ((z[c] - z[b * m + a]) / L[t])**1.25; tot += s[t]
            if back:
                if tot > 0:
                    for t in range(8):
                        if s[t] > 0: area[(y + dj[t]) * m + x + di[t]] += area[c] * s[t] / tot
            else:
                on, d = 1.0, 0.0
                if tot > 0:
                    v = min(max((np.log2(area[c]) - lo) / (hi - lo), 0), 1); on = v * v * (3 - 2 * v)
                    for t in range(8):
                        if s[t] > 0: d += base[(y + dj[t]) * m + x + di[t]] * s[t] / tot
                base[c] = on * h[y, x] + (1 - on) * d
    return area.reshape(n, m), np.maximum(h - base.reshape(n, m), 0)


@numba.njit(cache=True)
def ss(a, b, x):
    t = min(max((x - a) / (b - a), 0.), 1.)
    return t * t * (3 - 2 * t)


@numba.njit(cache=True)
def cliffs(h, ge, gn, M):
    n, m = h.shape
    out = np.zeros((n, m))
    ri, rj = int(600 / np.hypot(M[0, 0], M[0, 1])) + 1, int(600 / np.hypot(M[1, 0], M[1, 1])) + 1
    for y in range(n):
        for x in range(m):
            st = ss(.7536, .9325, np.hypot(ge[y, x], gn[y, x]))
            if st == 0: continue
            for b in range(max(y - rj, 0), min(y + rj + 1, n)):
                for a in range(max(x - ri, 0), min(x + ri + 1, m)):
                    up = h[y, x] - h[b, a]
                    if up * st <= out[b, a]: continue
                    dx = (x - a) * M[0, 0] + (y - b) * M[1, 0]; dy = (x - a) * M[0, 1] + (y - b) * M[1, 1]
                    l = max(np.hypot(dx, dy), 1.)
                    v = up * st * (1 - ss(400., 600., l)) * ss(-.25, 0., (dx * ge[b, a] + dy * gn[b, a]) / l)
                    if v > out[b, a]: out[b, a] = v
    return out


def place(idx, e, n, half, bed, files=None):
    """A Place from the cache, with this kind of bare rock."""
    c = f"{W}/cache/{e:.0f}-{n:.0f}-{half:.0f}{'' if files is None else '-f'}.pickle"
    if not os.path.exists(c):
        os.makedirs(f"{W}/cache", exist_ok=True)
        with open(f"{c}.{os.getpid()}", "wb") as f:
            pickle.dump(Place(idx, e, n, half, files), f)
        os.replace(f"{c}.{os.getpid()}", c)
    with open(c, "rb") as f:
        p = pickle.load(f)
    if not hasattr(p, "even"):  # 2 m samples do not fill a 17 m cell evenly: move each mean to the cell's middle
        g = np.arange(-half, half, 2.0) + 1.0
        ci, cj = p.cells(*np.meshgrid(g, -g), 8192.0)
        a, b = np.floor(ci).astype(int) + p.k, np.floor(cj).astype(int) + p.k
        ok = (a >= 0) & (b >= 0) & (a < 2 * p.k) & (b < 2 * p.k)
        m = lambda v: (np.bincount(b[ok] * 2 * p.k + a[ok], v[ok], 4 * p.k**2) / np.maximum(np.bincount(b[ok] * 2 * p.k + a[ok], minlength=4 * p.k**2), 1)).reshape(2 * p.k, 2 * p.k)
        gj, gi = np.gradient(p.h19)
        p.h19 = p.h19 - gi * (m(ci - np.floor(ci)) - .5) - gj * (m(cj - np.floor(cj)) - .5)
        p.h18 = (p.h19[::2, ::2] + p.h19[1::2, ::2] + p.h19[::2, 1::2] + p.h19[1::2, 1::2]) / 4
        p.even = True
        with open(f"{c}.{os.getpid()}", "wb") as f:
            pickle.dump(p, f)
        os.replace(f"{c}.{os.getpid()}", c)
    z = ndimage.convolve(ndimage.convolve(p.h19, np.array([[1, 2, 1]]) / 4), np.array([[1], [2], [1]]) / 4)
    M = p.M / 2
    K = lambda a: ndimage.correlate(z, np.array(a, float))
    hii, hjj = K([[1, -2, 1]] * 3) / 3, K([[1] * 3, [-2] * 3, [1] * 3]) / 3
    hij = K([[1, 0, -1], [0, 0, 0], [-1, 0, 1]]) / 4
    det = M[0, 0] * M[1, 1] - M[0, 1] * M[1, 0]
    u, v = (M[1, 1] / det, -M[0, 1] / det), (-M[1, 0] / det, M[0, 0] / det)
    Q = lambda x, y: x[0] * y[0] * hii + (x[0] * y[1] + x[1] * y[0]) * hij + x[1] * y[1] * hjj
    gi, gj = K([[-1, 0, 1]] * 3) / 6, K([[-1] * 3, [0] * 3, [1] * 3]) / 6
    ge, gn = u[0] * gi + u[1] * gj, v[0] * gi + v[1] * gj
    ee, en, nn, s2 = Q(u, u), Q(u, v), Q(v, v), ge**2 + gn**2 + 4e-4
    mean = .5 * (ee + nn) * 4e-4
    p.f[:4] = [ge, gn, (ge**2 * ee + 2 * ge * gn * en + gn**2 * nn + mean) / s2, (gn**2 * ee - 2 * ge * gn * en + ge**2 * nn + mean) / s2]
    p.twist = ((ge**2 - gn**2) * Q(u, v) + ge * gn * (Q(v, v) - Q(u, u))) / (ge**2 + gn**2 + 4e-4)
    p.ground = np.where(p.soil == 99, KINDS.index(bed), p.soil)
    return p


def block(e, n, bed):
    """The block `windows` made that holds this place: 6.8 km wide where the 1 m lidar is, else 1 km."""
    have = [tuple(map(float, os.path.basename(f).split("-")[:3])) for f in glob.glob(f"{W}/cache/*-f.pickle")]
    x, y, h = max((b for b in have if max(abs(e - b[0]), abs(n - b[1])) < b[2] - 160), key=lambda b: (b[2] > 3000, -abs(e - b[0]) - abs(n - b[1])))
    return place(None, x, y, h, bed, [])


def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


class Place:
    """Fields around (e, n) on level-19 cells; `half` metres of lidar each way."""

    def __init__(self, idx, e, n, half, files=None):
        self.e, self.n = e, n
        self.face, self.i, self.j = address(e, n)
        self.M = metric18(self.face, self.i, self.j)
        self.inv = np.linalg.inv(self.M)  # (d_east, d_north) @ inv = level-18 cells along i, j
        # whole level-18 cells: their corner nearest the place
        self.i0, self.j0 = round(self.i / 16384) * 16384, round(self.j / 16384) * 16384
        k = int(half / 40) * 2  # level-19 cells each way
        self.k = k
        step = 2.0
        g = np.arange(-half, half, step) + step / 2
        z = np.full((g.size, g.size), np.nan, np.float32)
        for r in sorted(files or idx, key=lambda r: -r[2]):  # 1 m tiles are wide: take them first
            if r[3] > e + half or r[3] + r[1][1] * r[2] < e - half or r[4] < n - half or r[4] - r[1][0] * r[2] > n + half:
                continue
            q = int(round(step / r[2]))
            c = crop(r, e, n, half)[q // 2::q, q // 2::q]
            z = np.where(np.isnan(z), c, z)
        E, N = np.meshgrid(g, -g)
        ci, cj = self.cells(E, N, 8192.0)
        a, b = np.floor(ci).astype(int) + k, np.floor(cj).astype(int) + k
        ok = np.isfinite(z) & (a >= 0) & (b >= 0) & (a < 2 * k) & (b < 2 * k)
        idn = b[ok] * 2 * k + a[ok]
        s, c = np.bincount(idn, z[ok], 4 * k * k), np.bincount(idn, minlength=4 * k * k)
        h = np.where(c > 20, s / np.maximum(c, 1), np.nan).reshape(2 * k, 2 * k)
        self.hole = np.isnan(h)
        if self.hole.any():
            h = h[tuple(ndimage.distance_transform_edt(self.hole, return_distances=False, return_indices=True))]
        self.h19 = h
        self.h18 = (h[::2, ::2] + h[1::2, ::2] + h[::2, 1::2] + h[1::2, 1::2]) / 4
        M19 = self.M / 2
        len_ = np.hypot(M19[:, 0], M19[:, 1])
        det = M19[0, 0] * M19[1, 1] - M19[0, 1] * M19[1, 0]
        area, above = drain(h.astype(np.float64), len_[0], len_[1], abs(det))
        z = ndimage.convolve(ndimage.convolve(h, np.array([[1, 2, 1]]) / 4), np.array([[1], [2], [1]]) / 4)
        K = lambda a: ndimage.correlate(z, np.array(a, float))
        gi, gj = K([[-1, 0, 1]] * 3) / 6, K([[-1] * 3, [0] * 3, [1] * 3]) / 6
        hii, hjj = K([[1, -2, 1]] * 3) / 3, K([[1] * 3, [-2] * 3, [1] * 3]) / 3
        hij = K([[1, 0, -1], [0, 0, 0], [-1, 0, 1]]) / 4
        [[p, q], [r, t]] = M19
        u, v = (t / det, -q / det), (-r / det, p / det)
        ge, gn = u[0] * gi + u[1] * gj, v[0] * gi + v[1] * gj
        Q = lambda x, y: x[0] * y[0] * hii + (x[0] * y[1] + x[1] * y[0]) * hij + x[1] * y[1] * hjj
        ee, en, nn = Q(u, u), Q(u, v), Q(v, v)
        s2, kk = ge**2 + gn**2, 4e-4
        mean = .5 * (ee + nn) * kk
        al = (ge**2 * ee + 2 * ge * gn * en + gn**2 * nn + mean) / (s2 + kk)
        ac = (gn**2 * ee - 2 * ge * gn * en + ge**2 * nn + mean) / (s2 + kk)
        half2 = lambda a: (a[::2, ::2] + a[1::2, ::2] + a[::2, 1::2] + a[1::2, 1::2]) / 4
        cl = ndimage.zoom(cliffs(self.h18.astype(np.float64), half2(ge).astype(np.float64), half2(gn).astype(np.float64), self.M), 2, order=1, grid_mode=True, mode="nearest")
        slope = np.sqrt(s2)
        rock = .6 * smooth(.7, 1.2, slope)
        by = (above < 6) & (area > 1e6)
        gr = np.full(h.shape, KINDS.index("colluvium"))
        gr[(slope < .6) & (h > 2450)] = KINDS.index("till")
        gr[(slope < .25) & (by | (h < 1585))] = KINDS.index("alluvium")
        gr[(slope < .03) & (h < 1585) & ~by] = KINDS.index("lakebeds")
        gr[(slope < .01) & (h < 1286)] = KINDS.index("playa")
        gr[rock >= .1] = 99
        self.f = [ge, gn, al, ac, np.log2(area), above, cl, rock]
        self.soil = gr

    def cells(self, E, N, unit):
        """Cells (units of 2^-32 of the face) from the corner (i0, j0)."""
        a = E * self.inv[0, 0] + N * self.inv[1, 0]
        b = E * self.inv[0, 1] + N * self.inv[1, 1]
        return (a * 16384 + self.i - self.i0) / unit, (b * 16384 + self.j - self.j0) / unit

    def coarse(self, E, N):
        a, b = self.cells(E, N, 16384.0)
        k = self.k / 2 - .5
        return ndimage.map_coordinates(self.h18, [b + k, a + k], order=3, mode="nearest")

    def points(self, E, N):
        a, b = self.cells(E, N, 8192.0)
        k = self.k - .5
        at = [b + k, a + k]
        v = [ndimage.map_coordinates(f, at, order=1, mode="nearest") for f in self.f + [self.twist]]
        v[4] = 2**v[4]
        near = tuple(np.clip(np.round(c).astype(int), 0, 2 * self.k - 1) for c in at)
        out = np.empty(E.shape + (13,), np.uint32)
        ai, bi = self.cells(E, N, 1.0)
        out[..., 0], out[..., 1] = (self.i0 + ai).astype(np.uint64), (self.j0 + bi).astype(np.uint64)
        for q, x in enumerate([self.coarse(E, N)] + v[:-1] + [None] + v[-1:]):
            if x is None: continue
            out[..., 2 + q] = x.astype(np.float32).view(np.uint32)
        out[..., 11] = self.ground[near]
        return out

    def run(self, exe, E, N, mode, tag):
        """Height times weight, and weight: summed over the kinds of ground by their share, as `grounds()` of
        fields.rs asks. With the nearest kind alone the picture is cut along straight cell edges."""
        at = [c + self.k - .5 for c in self.cells(E, N, 8192.0)[::-1]]
        out = np.zeros(E.shape + (2,), np.float32)
        p = self.points(E, N)
        for kind in np.unique(p[..., 11]):
            share = ndimage.map_coordinates((self.ground == kind).astype(np.float32), at, order=1, mode="nearest")
            q = share > 0
            p[..., 11] = kind
            out[q] += share[q][:, None] * self.call(exe, p[q], mode, tag)
        return out

    def call(self, exe, p, mode, tag):
        head = np.concatenate([np.array([self.face], np.uint32), self.M.astype(np.float32).ravel().view(np.uint32)])
        a, b = f"{W}/tmp/{tag}.in", f"{W}/tmp/{tag}.out"
        with open(a, "wb") as f:
            f.write(head.tobytes()); f.write(p.tobytes())
        subprocess.run([exe, a, b, mode], check=True)
        return np.fromfile(b, np.float32).reshape(-1, 2)


    def means(self, exe, E, N, name):
        """What form-sum takes out: the blend's mean over each level-18 cell, as its hump (ADR 0350)."""
        a, b = self.cells(E, N, 16384.0)
        a0, b0 = int(np.floor(a.min())), int(np.floor(b.min()))
        na, nb = int(np.floor(a.max())) - a0 + 1, int(np.floor(b.max())) - b0 + 1
        k = np.arange(64)
        u, v = (k << 8 | (k * 27 & 63) << 2 | 2) / 16384, ((k * 19 & 63) << 8 | (k * 45 & 63) << 2 | 2) / 16384
        A, B = (np.arange(na) + a0)[None, :, None] + u, (np.arange(nb) + b0)[:, None, None] + v
        A, B = np.broadcast_arrays(A - (self.i - self.i0) / 16384, B - (self.j - self.j0) / 16384)
        m = self.run(exe, A * self.M[0, 0] + B * self.M[1, 0], A * self.M[0, 1] + B * self.M[1, 1], "raw", f"mean-{name}-{os.getpid()}")[..., 0].mean(-1)
        u, v = a - np.floor(a), b - np.floor(b)
        hump = lambda t: 30 * t * t * (1 - t)**2
        return m[np.floor(b).astype(int) - b0, np.floor(a).astype(int) - a0] * hump(u) * hump(v)


def build(form):
    name = os.path.basename(form)[:-3]
    d = f"{W}/build/{name}-{hashlib.sha1(open(form, 'rb').read() + open(f'{HERE}/harness.rs', 'rb').read()).hexdigest()[:8]}"
    if not os.path.exists(f"{d}/gen"):
        os.makedirs(d, exist_ok=True)
        src = open(form).read()
        own = os.path.join(os.path.dirname(form), "site.rs")
        open(f"{d}/site.rs", "w").write(open(own if os.path.exists(own) else f"{HERE}/site.rs").read())
        src = re.sub(r"use super::site::", "use site::", src) if "mod site;" not in src else src
        if "mod site;" not in src:
            src = src.replace("use site::", '#[path = "site.rs"] mod site;\nuse site::', 1)
        body = open(f"{HERE}/harness.rs").read()
        if not re.search(r"^pub fn raw\(\w+: &Site, \w+: \[u32; 4\]\) -> f32", src, re.M):
            body = body.replace("raw(&s, [11, 22, 33, 44])", "0.0")
        site = open(f"{d}/site.rs").read()
        if "pub twist: f32" not in site:
            body = body.replace("s.twist = f(p[12]);", "")
        body = body.replace("Ground::", "site::Ground::").replace("Site {", "site::Site {")
        open(f"{d}/gen.rs", "w").write(src + body)
        r = subprocess.run(["rustc", "--edition", "2024", "-O", "-A", "warnings", f"{d}/gen.rs", "-o", f"{d}/gen"], capture_output=True, text=True)
        if r.returncode:
            sys.exit(r.stderr[:3000])
    return name, f"{d}/gen"


def test_square(e, n):
    return (int(e // 1000) + int(n // 1000)) % 3 == 0


def windows(idx, exe, bed, name):
    """Weight at 6 x 6 places of every 300 m window that lies in one 1 km square: windows x 36, centres, spacing."""
    c = f"{W}/cache/windows.npz"
    if not os.path.exists(c):
        wide, seen, pts, pos, dx = [r for r in idx if r[2] == 1.0], set(), [], [], []
        for r in idx:
            size = r[1][0] * r[2]
            if size > 5000:
                if (r[3] // 1000, r[4] // 1000) in seen: continue
                seen.add((r[3] // 1000, r[4] // 1000))
                blocks, half, files = [(r[3] + a, r[4] - b) for a in (2500, 7500) for b in (2500, 7500)], 3400, wide
            else:
                blocks, half, files = [(r[3] + size / 2, r[4] - size / 2)], size / 2 + 40, [r]
            for e, n in blocks:
                p = place(idx, e, n, half, "quartzite", files)
                if p.hole.mean() > .6: continue
                p.ground = p.soil
                q = min(half - 80, 2500)
                g = np.arange(-q, q, 50) + 25
                E, N = np.meshgrid(g, -g)
                v = p.points(E, N)
                a, b = p.cells(E, N, 8192.0)
                hole = p.hole[np.clip(b + p.k, 0, 2 * p.k - 1).astype(int), np.clip(a + p.k, 0, 2 * p.k - 1).astype(int)]
                for y in range(g.size // 6):
                    for x in range(g.size // 6):
                        t = np.s_[y * 6:y * 6 + 6, x * 6:x * 6 + 6]
                        cx, cy = e + E[t].mean(), n + N[t].mean()
                        if not hole[t].any() and len({test_square(cx + i, cy + j) for i in (-150, 150) for j in (-150, 150)}) == 1:
                            pts.append(v[t].reshape(36, -1)); pos.append((cx, cy)); dx.append(r[2])
                head = np.concatenate([np.array([p.face], np.uint32), p.M.astype(np.float32).ravel().view(np.uint32)])
        np.savez(c, pts=np.array(pts), pos=np.array(pos), dx=np.array(dx), head=head)
    z = np.load(c)
    p = z["pts"].copy()
    p[..., 11][p[..., 11] == 99] = KINDS.index(bed)
    f = f"{W}/tmp/find-{name}-{os.getpid()}"
    open(f + ".in", "wb").write(z["head"].tobytes() + p.tobytes())
    subprocess.run([exe, f + ".in", f + ".out", "weight"], check=True)
    return np.fromfile(f + ".out", np.float32).reshape(-1, 36, 2)[..., 1], z["pos"], z["dx"]


def find(form, bed, seed):
    """Per 300 m window: mean of the weight and share over 0.5. Ten of the best, drawn by a seed."""
    name, exe = build(form)
    idx = index()
    w, pos, dx = windows(idx, exe, bed, name)
    rows = [(float(c.mean()), float((c > .5).mean()), x, y, test_square(x, y), d) for c, (x, y), d in zip(w, pos, dx)]
    rows.sort(reverse=True)
    print(name, "windows", len(rows), "mean weight over all", round(float(np.mean([r[0] for r in rows])), 3))
    rng = np.random.default_rng(seed)
    drawn = []
    for split in (True, False):
        top = [r for r in rows if r[4] == split][:40]
        draw = rng.permutation(len(top))[:3]
        drawn += [(top[k][2], top[k][3]) for k in draw[:1]]
        for k in draw:
            print("test" if split else "fit ", "E %.0f N %.0f weight %.2f share %.2f dx %.1f" % (top[k][2], top[k][3], top[k][0], top[k][1], top[k][5]))
    return drawn


def shade(h, dx, az, alt):
    gx = np.gradient(h, dx, axis=1); gy = -np.gradient(h, dx, axis=0)
    l = [np.sin(az) * np.cos(alt), np.cos(az) * np.cos(alt), np.sin(alt)]
    return (-gx * l[0] - gy * l[1] + l[2]) / np.sqrt(1 + gx**2 + gy**2)  # below 0 is kept: shade stays readable


def draw(form, name, e, n, dx, lid, co, dh, w, E, N, src):
    gx = np.polyfit(E.ravel(), co.ravel(), 1)[0]; gy = np.polyfit(N.ravel(), co.ravel(), 1)[0]
    asp = np.arctan2(-gx, -gy)
    az = max([asp + np.pi / 2, asp - np.pi / 2], key=lambda a: np.cos(a - np.radians(315)))
    pics = [shade(h, dx, az, np.radians(35)) for h in (lid, co, co + dh)]
    lo, hi = np.quantile(np.concatenate([q.ravel() for q in pics]), [.003, .997])
    order = np.random.default_rng(int.from_bytes(os.urandom(8), "little")).permutation(3)
    px = 640
    sheet = Image.new("L", (3 * px + 20, px), 255)
    for x, c in enumerate(order):
        q = pics[c][int(4 / dx):-int(4 / dx), int(4 / dx):-int(4 / dx)]
        im = Image.fromarray((np.clip((q - lo) / (hi - lo + 1e-6), 0, 1) * 255).astype(np.uint8))
        sheet.paste(im.resize((px, px), Image.LANCZOS), (x * (px + 10), 0))
    tag = f"{name}-{int(e)}-{int(n)}"
    sheet.save(f"{W}/out/{tag}.jpg", quality=88)
    res = lambda h: np.sqrt(np.mean((h - co - ndimage.uniform_filter(h - co, int(33 / dx)))**2))
    num = f"rms finer than 33 m: lidar {res(lid):.3f} generator {res(co + dh):.3f}; weight mean {w.mean():.2f}; |dh| max {abs(dh).max():.2f}; lidar {src}"
    with open(f"{W}/keys/{tag}.txt", "a") as f:
        f.write(f"{form} left to right: " + ", ".join(["lidar", "coarse", "generator"][c] for c in order) + "; " + num + "\n")
    print("made", tag, "test" if test_square(e, n) else "fit", "slope %.2f" % np.hypot(gx, gy), "elev %.0f" % co.mean(), flush=True)


def blind(form, bed, places, size=300):
    name, exe = build(form)
    idx = index()
    for d in ("keys", "out", "tmp"):
        os.makedirs(f"{W}/{d}", exist_ok=True)
    for e, n in places:
        for r in idx:
            lid = crop(r, e, n, size / 2 + 4)
            if np.isfinite(lid).all(): break
        else:
            print("no full lidar at", e, n); continue
        dx = r[2]
        g = np.arange(lid.shape[0]) * dx - lid.shape[0] * dx / 2 + dx / 2
        E, N = np.meshgrid(g, -g)
        p = block(e, n, bed)
        E, N = E + e - p.e, N + n - p.n  # metres from the middle of the block
        co = p.coarse(E, N)
        k = 2 if dx == 1.0 else 1  # a cell of the survey is a mean, so the generator's is too
        o = (np.arange(k) + .5) / k * dx - dx / 2
        s = np.zeros(E.shape + (2,), np.float32)
        raw = re.search(r"^pub fn raw\(\w+: &Site, \w+: \[u32; 4\]\) -> f32", open(form).read(), re.M) is not None
        mean = p.means(exe, E, N, name) if raw else 0.0
        for a in o:
            for b in o:
                s += p.run(exe, E + a, N + b, "raw" if raw else "full", f"blind-{name}-{os.getpid()}") / k**2
        s[..., 0] -= mean
        draw(form, name, e, n, dx, lid, co, s[..., 0], s[..., 1], E, N, os.path.basename(r[0]))


if __name__ == "__main__":
    os.makedirs(f"{W}/tmp", exist_ok=True)
    if sys.argv[1] == "find":
        find(sys.argv[2], sys.argv[3], int(sys.argv[4]) if len(sys.argv) > 4 else 1)
    elif sys.argv[1] == "auto":  # find, then blind sheets of the first place drawn from each split
        blind(sys.argv[2], sys.argv[3], find(sys.argv[2], sys.argv[3], int(sys.argv[4]) if len(sys.argv) > 4 else 1))
    elif sys.argv[1] == "queue":  # FORM.rs:BED:SEED ..., one after the other
        for q in sys.argv[2:]:
            f, b, k = q.split(":")
            try:
                blind(f, b, find(f, b, int(k)))
            except (Exception, SystemExit) as x:
                print("FAILED", f, repr(x)[:1500], flush=True)
    else:
        v = list(map(float, sys.argv[4:]))
        blind(sys.argv[2], sys.argv[3], list(zip(v[::2], v[1::2])))
