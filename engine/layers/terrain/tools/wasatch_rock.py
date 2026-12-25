"""Regenerate Wasatch rock from the lidar: drainage cut along joints, then joint-bounded
blocks with planar faces, at L24. Propagates the change to every coarser page.
See docs/research/olympus-joints.md. All fields use planet-fixed metres and integer hashes.
"""
import argparse
import hashlib
import heapq
import json
import struct
import time
from pathlib import Path

import numba as nb
import numpy as np
from scipy.ndimage import gaussian_filter, grey_opening, map_coordinates

import height_preview as hp
import olympus_joints as oj
from olympus_formations import coarser, overlay
from olympus_joints import P, bp

# L21 page centre and full width (even), inside the survey.
WINDOWS = {"face": (936, 8475, 10),  # a quick trial piece of Olympus
           "olympus": (938, 8476, 24), "twin": (964, 8487, 24), "lone": (996, 8482, 10)}
SEED = np.uint64(oj.SEED)

# Unit normals (east, north, up): two steep joint families and the beds. Read from the lidar
# of the Olympus window: planes through each sharp furrow and its face normal, clustered.
SETS = np.array([[0.95, 0.31, 0.05], [0.10, 0.97, 0.15], [-0.53, 0.77, 0.37]])
SETS /= np.linalg.norm(SETS, axis=1)[:, None]


@nb.njit(inline="always")
def mix(a, b):
    k = (np.uint64(a) ^ (np.uint64(b) * np.uint64(0x9E3779B97F4A7C15))) ^ SEED
    k = (k ^ (k >> np.uint64(30))) * np.uint64(0xBF58476D1CE4E5B9)
    k = (k ^ (k >> np.uint64(27))) * np.uint64(0x94D049BB133111EB)
    return k ^ (k >> np.uint64(31))


@nb.njit(inline="always")
def u01(k, s):
    return ((k >> np.uint64(s)) & np.uint64(65535)) / 65535.0


@nb.njit(inline="always")
def ramp(t):
    t = min(max(t, 0.0), 1.0)
    return t * t * (3 - 2 * t)


@nb.njit(inline="always")
def noise3(x, y, z, fam):
    i, j, k = np.floor(x), np.floor(y), np.floor(z)
    fx, fy, fz = x - i, y - j, z - k
    fx, fy, fz = fx * fx * (3 - 2 * fx), fy * fy * (3 - 2 * fy), fz * fz * (3 - 2 * fz)
    r = 0.0
    for c in range(8):
        a, b, d = c & 1, (c >> 1) & 1, c >> 2
        key = mix(mix(mix(np.int64(i) + a, fam), np.int64(j) + b), np.int64(k) + d)
        r += ((fx if a else 1 - fx) * (fy if b else 1 - fy) * (fz if d else 1 - fz)) * u01(key, 8)
    return 2 * r - 1


@nb.njit(inline="always")
def slab(c, s, fam):
    """Index of the irregular slab holding c, distance to its nearest boundary plane."""
    q = c / s
    k = np.int64(np.floor(q))
    lo = k + 0.55 * u01(mix(k, fam), 4)
    if q < lo:
        k -= 1
        hi = lo
        lo = k + 0.55 * u01(mix(k, fam), 4)
    else:
        hi = k + 1 + 0.55 * u01(mix(k + 1, fam), 4)
    if q - lo < hi - q:
        return k, (q - lo) * s, k
    return k, (hi - q) * s, k + 1


# The block frame, oldest joints first: strike joints (long ledges across the face), dip joints
# (clefts down it), beds. The same directions as geology's joint network: beds dip 52.7 degrees
# toward 340.1 (lidar, confirmed by UGS map M-285DM). Rows are unit normals (east, north, up).
DIP, AZ = np.radians(52.7), np.radians(340.1)
BLOCK = np.array([[-np.cos(DIP) * np.sin(AZ), -np.cos(DIP) * np.cos(AZ), np.sin(DIP)],
                  [np.cos(AZ), -np.sin(AZ), 0.0],
                  [np.sin(DIP) * np.sin(AZ), np.sin(DIP) * np.cos(AZ), np.cos(DIP)]])


@nb.njit(inline="always")
def cell_of(c, s, fam):
    """Slab index and bounds (metres) with spacing that varies along the axis."""
    c = c + 1.3 * s * noise3(c / (7 * s), 0.5, fam + 0.5, fam)
    q = c / s
    k = np.int64(np.floor(q))
    lo = k + 0.6 * u01(mix(k, fam), 4)
    if q < lo:
        k -= 1
        hi = lo
        lo = k + 0.6 * u01(mix(k, fam), 4)
    else:
        hi = k + 1 + 0.6 * u01(mix(k + 1, fam), 4)
    return k, (lo - q) * s, (hi - q) * s  # bounds relative to c, metres (locally)


@nb.njit(cache=True, parallel=True, fastmath=True)
def cleft_field(h, fr, lead, sizes, width, course, fam):
    """Weakness 0..1 along the two steep joint sets. A few great clefts run through. All others
    belong to one course between two cross ledges: each course has its own spacing and lean, so
    clefts end on ledges, meet and part instead of running side by side down the whole face."""
    out = np.zeros_like(h)
    n, m = h.shape
    for y in nb.prange(n):
        for x in range(m):
            e, nn, z = fr[0, 0]*x + fr[0, 1]*y + fr[0, 2], fr[1, 0]*x + fr[1, 1]*y + fr[1, 2], h[y, x] - 2500
            q = 1.5 * course
            across = BLOCK[0, 0]*e + BLOCK[0, 1]*nn + BLOCK[0, 2]*z + 0.35 * course * noise3(e / q, nn / q, z / q, fam + 40)
            row, lo, hi = cell_of(across, course, fam + 41)
            best = 0.0
            for a in range(2):
                q = 3.0 * sizes[a]
                bend = 0.45 * sizes[a] * noise3(e / q, nn / q, z / q, fam + 10 + a)
                c = SETS[a, 0]*e + SETS[a, 1]*nn + SETS[a, 2]*z + bend
                q = 2.5 * sizes[a]
                for great in range(2):
                    if great:
                        s, cc, k = 2.6 * sizes[a], c, np.int64(0)
                    else:
                        own = mix(row, fam + 50 + a)
                        s = sizes[a] * (0.5 + 1.1 * u01(own, 0)**2)
                        cc, k = c + 0.9 * (u01(own, 16) - 0.5) * 0.5 * (lo + hi), row
                    _, d, plane = slab(cc, s, fam + a + 2 * great)
                    key = mix(mix(plane, k), fam + 20 + a + 2 * great)
                    live = ramp(0.35 + 1.8 * noise3(e / q + 7 * a, nn / q, z / q + (key & np.uint64(255)), fam + 30))
                    force = 0.55 + 0.45 * u01(key, 32) if great else 0.1 + 0.9 * u01(key, 32)**2
                    w = width * (0.4 + 1.2 * force)
                    best = max(best, (1.0 if a == lead[y, x] else 0.4) * force * live * max(0.0, 1 - d / w))
            out[y, x] = best
    return out


@nb.njit(cache=True)
def drainage(h, n8):
    """Priority flood (epsilon) from the border: receivers and an upstream-last order."""
    n, m = h.shape
    rec = np.full(n * m, -1, np.int64)
    order = np.empty(n * m, np.int64)
    done = np.zeros(n * m, np.bool_)
    heap = [(0.0, 0)]
    heap.pop()
    f = h.ravel()
    for x in range(m):
        for y in (0, n - 1):
            c = y * m + x
            if not done[c]:
                done[c] = True; rec[c] = c; heapq.heappush(heap, (float(f[c]), c))
    for y in range(1, n - 1):
        for x in (0, m - 1):
            c = y * m + x
            done[c] = True; rec[c] = c; heapq.heappush(heap, (float(f[c]), c))
    k = 0
    while heap:
        z, c = heapq.heappop(heap)
        order[k] = c; k += 1
        y, x = c // m, c % m
        for d in range(8):
            yy, xx = y + n8[d, 0], x + n8[d, 1]
            if yy < 0 or xx < 0 or yy >= n or xx >= m:
                continue
            q = yy * m + xx
            if not done[q]:
                done[q] = True
                rec[q] = c
                heapq.heappush(heap, (max(float(f[q]), z + 1e-4), q))
    return rec, order


@nb.njit(cache=True)
def steepest(h, rec, n8, dist):
    """Where a cell has a lower neighbour, follow the steepest one instead of the flood."""
    n, m = h.shape
    for y in range(1, n - 1):
        for x in range(1, m - 1):
            best, to = 0.0, -1
            for d in range(8):
                s = (h[y, x] - h[y + n8[d, 0], x + n8[d, 1]]) / dist[d]
                if s > best:
                    best, to = s, (y + n8[d, 0]) * m + x + n8[d, 1]
            if to >= 0:
                rec[y * m + x] = to
    return rec


@nb.njit(cache=True)
def toposort(rec):
    n = len(rec)
    count = np.zeros(n + 1, np.int64)
    for c in range(n):
        if rec[c] != c:
            count[rec[c] + 1] += 1
    start = np.cumsum(count)
    fill = start.copy()
    kids = np.empty(n, np.int64)
    for c in range(n):
        if rec[c] != c:
            kids[fill[rec[c]]] = c; fill[rec[c]] += 1
    order = np.empty(n, np.int64)
    k = 0
    for c in range(n):
        if rec[c] == c:
            order[k] = c; k += 1
    i = 0
    while i < k:
        c = order[i]; i += 1
        for q in range(start[c], start[c + 1]):
            order[k] = kids[q]; k += 1
    return order[:k]


@nb.njit(cache=True)
def incise(h, rec, order, kdt, m_exp, area0, dist_of, n8, w):
    """One implicit stream-power step (Braun and Willett 2013), slope exponent 1."""
    f = h.ravel().copy()
    area = np.full(f.size, area0)
    for i in range(len(order) - 1, -1, -1):
        c = order[i]
        if rec[c] != c:
            area[rec[c]] += area[c]
    for i in range(len(order)):
        c = order[i]
        r = rec[c]
        if r == c:
            continue
        dy, dx = r // w - c // w, r % w - c % w
        k = kdt.ravel()[c] * area[c] ** m_exp / dist_of[dy + 1, dx + 1]
        if f[c] > f[r]:
            f[c] = (f[c] + k * f[r]) / (1 + k)
    return f.reshape(h.shape), area.reshape(h.shape)


@nb.njit(cache=True, parallel=True)
def relax(h, limit, hold, dist, n8, steps):
    """Move height down slopes steeper than `limit` (rise over run, per cell). Conservative."""
    for _ in range(steps):
        d = np.zeros_like(h)
        n, m = h.shape
        for y in nb.prange(1, n - 1):
            for x in range(1, m - 1):
                s = 0.0
                for q in range(8):
                    yy, xx = y + n8[q, 0], x + n8[q, 1]
                    drop = h[yy, xx] - h[y, x]
                    lim = 0.5 * (limit[y, x] + limit[yy, xx]) * dist[q]
                    e = max(abs(drop) - lim, 0.0) * min(hold[y, x], hold[yy, xx])
                    s += e if drop > 0 else -e
                d[y, x] = s / 9
        h = h + d
    return h


N8 = np.array([[0, 1], [1, 0], [0, -1], [-1, 0], [1, 1], [1, -1], [-1, 1], [-1, -1]])


REPOSE = 0.70  # rise over run where coarse quartzite talus comes to rest, 35 degrees


def metric(fr):
    dist = np.hypot(*(fr[:, :2] @ N8[:, ::-1].T))
    of = np.ones((3, 3))
    for (y, x), v in zip(N8, dist):
        of[y + 1, x + 1] = v
    return dist, of


def slopes(h, fr):
    dj, di = np.gradient(h)
    inv = np.linalg.inv(fr[:, :2])
    return di * inv[0, 0] + dj * inv[1, 0], di * inv[0, 1] + dj * inv[1, 1]


def carve(h, fr, lead, rock, o):
    """Gullies at this level: clefts pick the lines, water joins them up, broad mass stays."""
    dist, of = metric(fr)
    weak = cleft_field(h, fr, lead, np.array([o.cleft, 1.5 * o.cleft]), o.cleft_width, o.course, 100)
    g = h - rock * o.notch * weak
    cell = abs(np.linalg.det(fr[:, :2]))
    k = o.incise * (0.02 + 0.10 * rock + 0.88 * rock * weak)
    for _ in range(o.steps):
        rec, _ = drainage(g, N8)
        rec = steepest(g, rec, N8, dist)
        g, area = incise(g, rec, toposort(rec), k, 0.45, cell, of, N8, h.shape[1])
        g = relax(g, np.where(rock > 0.2, 2.6, 0.75), np.ones_like(g), dist, N8, 4)
    loss = h - g
    # Uplift the ribs by the regional mean loss: relief grows, the mountain stays put.
    lift = gaussian_filter(loss, o.lift / dist[0])
    return h + rock * (lift - loss), rock, weak, area


@nb.njit(cache=True, parallel=True, fastmath=True)
def zones(h, fr, size, fam):
    """0..1: shattered rock alternates with sound rock over a few hundred metres."""
    out = np.empty(h.shape, np.float32)
    for y in nb.prange(h.shape[0]):
        for x in range(h.shape[1]):
            e, nn = fr[0, 0]*x + fr[0, 1]*y + fr[0, 2], fr[1, 0]*x + fr[1, 1]*y + fr[1, 2]
            z = h[y, x]
            v = noise3(e / size, nn / size, z / size, fam) + 0.5 * noise3(2.3 * e / size, 2.3 * nn / size, 2.3 * z / size, fam + 1)
            out[y, x] = ramp(0.45 + 1.6 * v)
    return out


def leading(h, fr):
    """Which steep family runs down this face (0 or 1). Its planes make the clefts."""
    ge, gn = slopes(h, fr)
    up = np.stack([ge, gn, ge * ge + gn * gn])
    along = [np.abs(np.tensordot(v, up, 1)) for v in SETS[:2]]
    return (along[1] < along[0]).astype(np.int64)


@nb.njit(cache=True, parallel=True, fastmath=True)
def stack(base, rock, fr, J, Ji, sizes, amp, fam):
    """Rebuild the hill from joint blocks. A block stands if its centre lies deep enough under
    the smoothed survey, by a margin that its key decides. The surface is the first standing
    block met from above, so every face lies on a joint or a bed."""
    n, m = base.shape
    out = base.copy()
    inv = np.linalg.inv(fr[:, :2])
    smin = min(sizes[0], sizes[1], sizes[2])
    for y in nb.prange(2, n - 2):
        for x in range(2, m - 2):
            if rock[y, x] < 0.02:
                continue
            e, nn = fr[0, 0]*x + fr[0, 1]*y + fr[0, 2], fr[1, 0]*x + fr[1, 1]*y + fr[1, 2]
            dx, dy = (base[y, x+2] - base[y, x-2]) / 4, (base[y+2, x] - base[y-2, x]) / 4
            ge, gn = dx * inv[0, 0] + dy * inv[1, 0], dx * inv[0, 1] + dy * inv[1, 1]
            L = min(np.sqrt(1 + ge*ge + gn*gn), 4.0)
            q = 4 * sizes[1]
            we = 0.09 * sizes[1] * noise3(e / q, nn / q, base[y, x] / q, fam + 50)
            wn = 0.09 * sizes[1] * noise3(e / q, nn / q, base[y, x] / q, fam + 51)
            z = base[y, x] + 0.8 * smin * L
            floor = base[y, x] - 1.1 * smin * L
            for _ in range(24):
                key = np.uint64(fam)
                m0 = m1 = m2 = 0.0
                down = 1e9
                for a in range(3):
                    c = J[a, 0] * (e + we) + J[a, 1] * (nn + wn) + J[a, 2] * (z - 2500)
                    size = sizes[a] * (0.6 + 0.9 * u01(key, 40)) if a else sizes[a]
                    k, lo, hi = cell_of(c + (size * u01(key, 24) if a else 0.0), size, fam + a)
                    key = mix(mix(key, k), fam + a)
                    mid = 0.5 * (lo + hi)
                    if a == 0: m0 = mid
                    elif a == 1: m1 = mid
                    else: m2 = mid
                    r = J[a, 2]
                    down = min(down, -lo / r if r > 1e-6 else (hi / -r if r < -1e-6 else 1e9))
                ce = Ji[0, 0]*m0 + Ji[0, 1]*m1 + Ji[0, 2]*m2
                cn = Ji[1, 0]*m0 + Ji[1, 1]*m1 + Ji[1, 2]*m2
                cz = Ji[2, 0]*m0 + Ji[2, 1]*m1 + Ji[2, 2]*m2
                px = min(max(x + inv[0, 0]*ce + inv[0, 1]*cn, 0.0), m - 2.01)
                py = min(max(y + inv[1, 0]*ce + inv[1, 1]*cn, 0.0), n - 2.01)
                depth = (hp.samp(base, px, py) - (z + cz)) / L
                if depth > (u01(key, 32) - 0.5) * amp * smin or z <= floor:
                    break
                z -= down + 1e-3
            out[y, x] = max(z, floor)
    return out


@nb.njit(cache=True, parallel=True, fastmath=True)
def ledges(h, rock, fr, axis, size, amount, fam):
    """Benches across the face: each bed-square slab weathers into a steep riser with a shelf
    on top. Spacing varies, and a shelf fades in and out along the face."""
    out = h.copy()
    q = 5 * size
    for y in nb.prange(h.shape[0]):
        for x in range(h.shape[1]):
            if rock[y, x] < 0.02:
                continue
            e, nn = fr[0, 0]*x + fr[0, 1]*y + fr[0, 2], fr[1, 0]*x + fr[1, 1]*y + fr[1, 2]
            c = axis[0] * e + axis[1] * nn + axis[2] * (h[y, x] - 2500)
            k, lo, hi = cell_of(c, size, fam)
            t = -lo / (hi - lo)
            riser = min(t / 0.3, 1.0)  # the lower 30% of the old slope climbs the whole riser
            key = mix(k, fam + 7)
            live = ramp(0.35 + 1.8 * noise3(e / q + (key & np.uint64(255)), nn / q, 0.5, fam + 8))
            out[y, x] += rock[y, x] * amount * live * (0.4 + 0.6 * u01(key, 16)) * (riser - t) * (hi - lo) / axis[2]
    return out


@nb.njit(cache=True, parallel=True, fastmath=True)
def chip(h, rock, fr, J, sizes, share, patch, fam):
    """Drop blocks from the exposed face. What stays keeps the larger block's plane."""
    out = h.copy()
    n, m = h.shape
    smin = min(sizes[0], sizes[1], sizes[2])
    for y in nb.prange(n):
        for x in range(m):
            if rock[y, x] < 0.02:
                continue
            e, nn = fr[0, 0]*x + fr[0, 1]*y + fr[0, 2], fr[1, 0]*x + fr[1, 1]*y + fr[1, 2]
            z = h[y, x] - 0.02
            broken = share * ramp(0.5 + 1.5 * noise3(e / patch, nn / patch, z / patch, fam + 60))
            for _ in range(3):
                key = np.uint64(fam)
                down = 1e9
                for a in range(3):
                    c = J[a, 0] * e + J[a, 1] * nn + J[a, 2] * (z - 2500)
                    size = sizes[a] * (0.6 + 0.9 * u01(key, 40)) if a else sizes[a]
                    k, lo, hi = cell_of(c + (size * u01(key, 24) if a else 0.0), size, fam + a)
                    key = mix(mix(key, k), fam + a)
                    r = J[a, 2]
                    down = min(down, -lo / r if r > 1e-6 else (hi / -r if r < -1e-6 else 1e9))
                if u01(key, 16) > broken:
                    break
                z -= min(down, 2.5 * smin) + 1e-3
            out[y, x] = min(z + 0.02, h[y, x])
    return out


@nb.njit(cache=True, parallel=True)
def debris(h, supply, dist, feed, steps):
    """Metres of loose rock (from lane scout-landform). Steep rock sheds `supply` per step; what
    is loose runs down the steepest way until it lies under the angle of repose, so chutes fill
    and spill as fans. Bounded steps: neighbouring windows agree."""
    n, m = h.shape
    d, q, to = np.zeros((n, m)), np.zeros((n, m)), np.empty((n, m), np.int8)
    for t in range(steps):
        for y in nb.prange(1, n - 1):
            for x in range(1, m - 1):
                best, k, z = 0.0, -1, h[y, x] + d[y, x]
                for a in range(8):
                    yy, xx = y + N8[a, 0], x + N8[a, 1]
                    e = (z - h[yy, xx] - d[yy, xx]) / dist[a] - REPOSE
                    if e > best:
                        best, k = e, a
                to[y, x], q[y, x] = k, (min(d[y, x], 0.4 * best * dist[k]) if k >= 0 else 0.0)
        g = d - q
        for y in nb.prange(1, n - 1):
            for x in range(1, m - 1):
                for a in range(8):
                    yy, xx = y - N8[a, 0], x - N8[a, 1]
                    if to[yy, xx] == a:
                        g[y, x] += q[yy, xx]
                if t < feed:
                    g[y, x] += supply[y, x]
        d = g
    return d


def load(src, window, level):
    x, y, count = window
    pi, pj = x - count // 2, y - count // 2
    s = 1 << (level - 21)
    h = oj.mosaic(oj.read_patch(src / f"L{level}.pages", level, pi * s, pj * s, count * s))
    return h, pi * s * P, pj * s * P


def exposed(path, i, j, n):
    """Measured bare-rock share (geology-0001, 38 m cells) at L23. A window starts on a page edge."""
    with path.open("rb") as f:
        magic, level, count, side = struct.unpack("<8sIII", f.read(20))
        if (magic, level, side) != (b"STWRPG01", 18, P):
            raise ValueError(f"Unexpected rock field in {path}")
        keys = np.frombuffer(f.read(12 * count), "<u4").reshape(-1, 3)
        rock = np.frombuffer(f.read(), np.uint8).reshape(count, P, P, 4)[..., 0] / 255
    at = {tuple(k): q for q, k in enumerate(keys.tolist())}
    x = (np.arange(n) + 0.5 + np.array([[i], [j]])) / 32 - 0.5
    lo = np.floor(x).astype(int)
    a, b = lo[:, 0] - 1
    m = lo[0, -1] - a + 3
    f = np.zeros((m, m))
    for v in range(m):
        for u in range(m):
            q = at.get((bp.FACE, (a + u) // P, (b + v) // P))
            if q is not None:
                f[v, u] = rock[q, (b + v) % P, (a + u) % P]
    return map_coordinates(f, np.meshgrid(x[1] - b, x[0] - a, indexing="ij"), order=1)


def generate(h, i, j, o):
    """Metres of change at L24 for a window whose first L23 cell is (i, j)."""
    t = time.time()
    def say(what):
        print(f"{what} {time.time()-t:.0f} s", flush=True)
    fr23 = hp.frame(23, i, j, len(h))
    broad = gaussian_filter(h, 7)
    slope = np.hypot(*slopes(broad, fr23))
    # Bedrock: steep, or fairly steep and rough. Smooth hillsides keep their soil.
    rough = np.sqrt(gaussian_filter((h - gaussian_filter(h, 5))**2, 12)) / np.hypot(1, slope)
    walls, crags = oj.smooth((slope - 1.4) / 0.3), oj.smooth((slope - 0.95) / 0.3) * oj.smooth((rough - 0.5) / 0.25)
    if o.rock_field:  # measured bare rock settles the cases slope cannot: smooth slabs yes, rough soil no
        bare = exposed(o.rock_field, i, j, len(h))
        crags = np.maximum(crags * oj.smooth(bare / 0.25), oj.smooth((slope - 0.75) / 0.25) * oj.smooth((bare - 0.35) / 0.25))
    rock = np.maximum(walls, crags)
    rock = np.clip(gaussian_filter(rock, 2), 0, 1).astype(np.float32)
    # A quiet face in the survey stays a slab.
    calm = 1 - oj.smooth((gaussian_filter(rough, 8) - o.calm) / 0.4)
    print("roughness deciles on rock", np.round(np.quantile(rough[rock > 0.5], np.arange(0.1, 1, 0.1)), 3), "rock", round(float((rock > 0.5).mean()), 3), flush=True)
    lead = leading(gaussian_filter(h, 24), fr23)
    say("masks")
    big = lambda a: np.clip(oj.expand(a), 0, 1).astype(np.float32)
    h24 = oj.expand(h).astype(np.float32)
    fr = hp.frame(24, 2 * i, 2 * j, len(h24))
    r24, c24 = big(rock), big(calm)
    Ji = np.linalg.inv(BLOCK)
    sound = 1 - o.quiet * c24
    broken = sound * (0.25 + 0.75 * zones(h24, fr, o.zone, 400))
    # The survey's own clefts are the great ones: the lidar smoothed them, so cut them deeper.
    low = h - gaussian_filter(h, 14)
    s = h24 + (o.deepen * r24 * oj.expand(np.minimum(low + 2.5, 0))).astype(np.float32)
    # The shallow folds the survey drapes over quiet slabs go: a slab is a plane between joints.
    s -= o.flatten * r24 * c24 * oj.expand(np.clip(h - gaussian_filter(h, 10), -2.5, 2.5)).astype(np.float32)
    s22 = oj.reduce2(oj.reduce2(s)).astype(np.float64)
    fr22 = hp.frame(22, i // 2, j // 2, len(s22))
    g = carve(s22, fr22, lead[::2, ::2], oj.reduce2(rock), o)[0]
    s = s + oj.expand(oj.expand(g - s22)).astype(np.float32)
    say("carve")
    for k, (size, amount) in enumerate(o.ledges):
        s = ledges(s, r24 * sound, fr, BLOCK[0], size, amount, 700 + 20 * k)
    for k, (size, amp, part) in enumerate(o.blocks):
        b = gaussian_filter(s, 0.12 * size / 0.55)
        v = stack(b, r24, fr, BLOCK, Ji, size * np.array(o.shape), amp, 500 + 100 * k)
        w = part * r24 * (sound if size > 30 else broken)
        s = s + w * (v - s)
        say(f"blocks {size} m")
    # Quiet slabs come off in sheets: thin beds broken along the joints.
    for k, (size, thick, part) in enumerate(o.sheets):
        b = gaussian_filter(s, 1.5)
        v = stack(b, r24, fr, BLOCK, Ji, size * np.array([o.shape[0], o.shape[1], thick / size]), 0.5, 800 + 100 * k)
        s = s + part * r24 * (0.2 + 0.8 * c24) * (0.15 + 0.85 * zones(h24, fr, 5 * size, 860 + 100 * k)) * (v - s)
        say(f"sheets {size} m")
    for k, (size, share) in enumerate(o.chips):
        s = s + r24 * broken * (chip(s, r24, fr, BLOCK, size * np.array(o.shape), share, 9 * size, 900 + 100 * k) - s)
        say(f"chips {size} m")
    l24 = np.repeat(np.repeat(lead, 2, 0), 2, 1)
    for k, (space, width, depth) in enumerate(o.cracks):
        s -= (depth * r24 * broken * cleft_field(h24, fr, l24, np.array([space, 1.7 * space]), width, 2.4 * space, 300 + 70 * k)).astype(np.float32)
    # Lone horns fall: nothing stands far above the rock 8 m around it.
    s -= r24 * np.maximum(s - grey_opening(s, 15) - 7, 0)
    dist, _ = metric(fr)
    s = relax(s.astype(np.float64), np.full(s.shape, 6.0), r24, dist, N8, 3)
    say("cracks")
    fallen = np.zeros([len(s) // 8] * 2)
    if o.talus:
        s21 = oj.reduce2(oj.reduce2(oj.reduce2(s)))
        fr21 = hp.frame(21, i // 4, j // 4, len(s21))
        steep = np.hypot(*slopes(s21, fr21))
        shed = o.talus * oj.reduce2(oj.reduce2(rock)) * oj.smooth((steep - 1.0) / 0.6) * (0.3 + 0.7 * oj.reduce2(oj.reduce2(oj.reduce2(broken / np.maximum(sound, 0.1)))).clip(0, 1))
        loose = gaussian_filter(debris(s21, shed, metric(fr21)[0], 40, 110), 0.7)
        print("talus: %.1f ha over 0.5 m, deepest %.1f m" % ((loose > 0.5).sum() * abs(np.linalg.det(fr21[:, :2])) / 1e4, loose.max()), flush=True)
        fallen = loose
        for _ in range(3):
            loose = oj.expand(loose)
        s = s + np.maximum(loose, 0)
        say("talus")
    d = s - h24
    d -= r24 * gaussian_filter(d, 25 / dist[0])
    edge = np.minimum(np.arange(len(d)), np.arange(len(d))[::-1])
    fade = oj.smooth((np.minimum.outer(edge, edge) - 64) / 400)
    return (fade * d).astype(np.float64), h24, fallen * fade[::8, ::8]


def options(p):
    p.add_argument("--window", nargs="+", default=["olympus", "twin", "lone"], choices=WINDOWS)
    p.add_argument("--rock-field", type=Path, help="geology R18.pages: where bare rock was measured")
    p.add_argument("--cleft", type=float, default=46, help="mean cleft spacing, m")
    p.add_argument("--course", type=float, default=120, help="mean distance of the cross ledges that end clefts, m")
    p.add_argument("--cleft-width", type=float, default=9)
    p.add_argument("--notch", type=float, default=34)
    p.add_argument("--incise", type=float, default=0.25)
    p.add_argument("--steps", type=int, default=3)
    p.add_argument("--lift", type=float, default=60)
    p.add_argument("--shape", type=float, nargs=3, default=[1.3, 1.0, 0.6], help="block edges over the size: between ledges, clefts, beds")
    p.add_argument("--blocks", type=json.loads, default=[[48, 0.25, 0.45], [20, 0.25, 0.85], [8, 0.35, 0.9]], help="size m, unevenness, share of the relief")
    p.add_argument("--sheets", type=json.loads, default=[[22, 2.6, 0.8]], help="size m, thickness m, share of the relief")
    p.add_argument("--ledges", type=json.loads, default=[], help="mean spacing m, strength, such as [[55, 0.7], [18, 0.6]]")
    p.add_argument("--chips", type=json.loads, default=[[4.5, 0.45], [2, 0.4]], help="size m, share fallen")
    p.add_argument("--calm", type=float, default=0.8, help="survey roughness, m, under which a face is a slab")
    p.add_argument("--quiet", type=float, default=0.85, help="how far slabs are left alone")
    p.add_argument("--deepen", type=float, default=2.0, help="extra depth of the survey's clefts")
    p.add_argument("--flatten", type=float, default=0.8, help="share of the shallow folds taken off quiet slabs")
    p.add_argument("--talus", type=float, default=0.035, help="m of rock shed by steep walls per step, 40 steps")
    p.add_argument("--zone", type=float, default=220, help="size of shattered and sound zones, m")
    p.add_argument("--cracks", type=json.loads, default=[[17, 2.6, 4]])


def finest(h, changed, i, j):
    """Encodable L24 pages wherever rock changed. Elsewhere L23 stays the finest data."""
    n = len(h) // P
    b = bp.BORDER
    pages = {}
    for y in range(1, n - 1):
        for x in range(1, n - 1):
            sl = np.s_[y*P-b:(y+1)*P+b, x*P-b:(x+1)*P+b]
            if changed[sl].any():
                pages[bp.FACE, i // P + x, j // P + y] = h[sl].astype(np.float32)
    return pages


def build(src, out, o):
    index = json.loads((src / "index.json").read_text())
    if max(r["level"] for r in index["levels"]) != 23 or any("overlay" in r for r in index["levels"]):
        raise ValueError("Expected original terrain pages through L23")
    regions, pages, fans = [], {}, {}
    for name in o.window:
        print(name, flush=True)
        h, i, j = load(src, WINDOWS[name], 23)
        fine, h24, fallen = generate(h, i, j, o)
        fans[name] = fallen.astype(np.float32)
        fine[np.abs(fine) < 1e-4] = 0
        pages |= finest(h24 + fine, fine != 0, 2 * i, 2 * j)
        regions.append((i, j, coarser(fine, 2 * i, 2 * j, 24)))
    out.mkdir(parents=True, exist_ok=False)
    np.savez_compressed(out / "talus.npz", **fans)  # metres of loose rock at L21, for wasatch_rock_field.py
    rows = sorted(index["levels"], key=lambda r: -r["level"])
    index["levels"].append(bp.write_samples(out, "L24.pages", 24, sorted(pages), lambda k: pages[k].astype(np.float64)))
    for row in rows:
        level = row["level"]
        (out / row["file"]).symlink_to((src / row["file"]).resolve())
        if level < 17 and max(np.abs(d).max() for _, _, d in regions) < 0.001 * 2**(23 - level):
            continue
        overlay(src, out, row, regions)
        regions = [(a // 2, b // 2, coarser(d, a, b, level)) for a, b, d in regions]
    index.pop("checkpoints", None)
    for row in index["levels"]:
        for key in {"L24.pages": ["file"]}.get(row["file"], ["overlay"] if "overlay" in row else []):
            row["sha256"] = hashlib.sha256((out / row[key]).read_bytes()).hexdigest()
    index["study"] = dict(name="wasatch-rock", measured_source=src.name, **{k: v for k, v in {**vars(o), "rock_field": str(o.rock_field)}.items() if k not in ("source", "out", "preview")})
    (out / "index.json").write_text(json.dumps(index, indent=1) + "\n")


def preview(src, out, o):
    out.mkdir(parents=True, exist_ok=True)
    h, i, j = load(src, WINDOWS[o.window[0]], 23)
    def ground(lat, lon):
        for lev in (23, 21, 19):
            a, b = bp.latlon_to_cell(bp.FACE, lev, lat, lon)
            try:
                p = oj.read_patch(src / f"L{lev}.pages", lev, int(a // P), int(b // P), 1)
                return float(p[0, 0, int(b % P) + bp.BORDER, int(a % P) + bp.BORDER])
            except ValueError:
                pass
        raise ValueError("no ground")
    poses = hp.poses(ground)
    names = {"face": ["vv014", "close"], "olympus": ["vv014", "close"], "twin": ["vv009"], "lone": ["vv009"]}[o.window[0]]
    d, h24, _ = generate(h, i, j, o)
    new = h24 + d
    print(f"rms change {d.std():.2f} max {np.abs(d).max():.1f} m", flush=True)
    for k in names:
        hp.view(new, 24, 2 * i, 2 * j, poses[k], out / f"{k}-new.jpg")
        if not (out / f"{k}-old.jpg").exists():
            hp.view(h, 23, i, j, poses[k], out / f"{k}-old.jpg")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--preview", action="store_true", help="CPU stills only, no pages")
    options(parser)
    args = parser.parse_args()
    (preview if args.preview else build)(args.source, args.out, args)
