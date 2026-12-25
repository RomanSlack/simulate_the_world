"""Regenerate Wasatch rock from the lidar: drainage cut along joints, then joint-bounded
blocks with planar faces, at L23. Propagates the change to every coarser page.
See docs/research/olympus-joints.md. All fields use planet-fixed metres and integer hashes.
"""
import argparse
import heapq
import json
import time
from pathlib import Path

import numba as nb
import numpy as np
from scipy.ndimage import gaussian_filter

import height_preview as hp
import olympus_joints as oj
from olympus_formations import coarser, overlay
from olympus_joints import P, bp

# L21 page centre and full width (even), inside the survey.
WINDOWS = {"olympus": (938, 8476, 24), "twin": (964, 8486, 28), "lone": (996, 8482, 10)}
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


@nb.njit(parallel=True, fastmath=True)
def cleft_field(h, fr, lead, sizes, width, fam):
    """Weakness 0..1 along the two steep joint sets. Each plane has its own strength and
    fades in and out along its length, so clefts start, stop and hand over."""
    out = np.zeros_like(h)
    n, m = h.shape
    for y in nb.prange(n):
        for x in range(m):
            e, nn, z = fr[0, 0]*x + fr[0, 1]*y + fr[0, 2], fr[1, 0]*x + fr[1, 1]*y + fr[1, 2], h[y, x] - 2500
            best = 0.0
            for a in range(2):
                q = 3.0 * sizes[a]
                bend = 0.45 * sizes[a] * noise3(e / q, nn / q, z / q, fam + 10 + a)
                c = SETS[a, 0]*e + SETS[a, 1]*nn + SETS[a, 2]*z + bend
                _, d, plane = slab(c, sizes[a], fam + a)
                key = mix(plane, fam + 20 + a)
                q = 2.5 * sizes[a]
                live = ramp(0.35 + 1.8 * noise3(e / q + 7 * a, nn / q, z / q + (key & np.uint64(255)), fam + 30))
                w = width * (0.5 + u01(key, 16))
                best = max(best, (1.0 if a == lead[y, x] else 0.4) * (0.25 + 0.75 * u01(key, 32)) * live * max(0.0, 1 - d / w))
            out[y, x] = best
    return out


@nb.njit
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


@nb.njit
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


@nb.njit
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


@nb.njit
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


@nb.njit(parallel=True)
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


def carve(h, fr, lead, o):
    """Gullies at this level: clefts pick the lines, water joins them up, broad mass stays."""
    dist, of = metric(fr)
    mass = gaussian_filter(h, 6)
    slope = np.hypot(*slopes(mass, fr))
    rock = oj.smooth((slope - 0.55) / 0.35)
    weak = cleft_field(h, fr, lead, np.array([o.cleft, 1.5 * o.cleft]), o.cleft_width, 100)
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


def leading(h, fr):
    """Which steep family runs down this face (0 or 1). Its planes make the clefts."""
    ge, gn = slopes(h, fr)
    up = np.stack([ge, gn, ge * ge + gn * gn])
    along = [np.abs(np.tensordot(v, up, 1)) for v in SETS[:2]]
    return (along[1] < along[0]).astype(np.int64)


@nb.njit(parallel=True, fastmath=True)
def block_ids(h, fr, lead, sizes, fam, parent):
    ids = np.empty(h.shape, np.uint64)
    col = np.empty(h.shape, np.uint64)
    n, m = h.shape
    for y in nb.prange(n):
        for x in range(m):
            e, nn, z = fr[0, 0]*x + fr[0, 1]*y + fr[0, 2], fr[1, 0]*x + fr[1, 1]*y + fr[1, 2], h[y, x] - 2500
            key = parent[y, x]
            for a in range(3):
                v = SETS[a if a == 2 else (a + lead[y, x]) % 2]
                q = 3.0 * sizes[a]
                bend = 0.45 * sizes[a] * noise3(e / q, nn / q, z / q, fam + 40 + a)
                # Ledges stop at the rib they cross, as bricks do at a joint.
                bond = sizes[a] * u01(key, 24) if a else 0.0
                k, _, _ = slab(v[0]*e + v[1]*nn + v[2]*z + bend + bond, sizes[a], fam + a)
                key = mix(mix(key, k), fam + a)
                if a == 0:
                    col[y, x] = key
            ids[y, x] = key
    return ids, col


@nb.njit
def fit(h, w, lab, nl):
    """Weighted least-squares plane per label. Returns centre, height, slopes, rms, area."""
    n, m = h.shape
    s = np.zeros((nl, 10))
    for y in range(n):
        for x in range(m):
            k = lab[y, x]
            if k < 0:
                continue
            v = h[y, x]
            t = s[k]
            t[0] += 1; t[1] += x; t[2] += y; t[3] += v
    s[:, 1] /= s[:, 0]; s[:, 2] /= s[:, 0]; s[:, 3] /= s[:, 0]
    for y in range(n):
        for x in range(m):
            k = lab[y, x]
            if k < 0:
                continue
            t = s[k]
            dx, dy, v = x - t[1], y - t[2], h[y, x] - t[3]
            t[4] += dx*dx; t[5] += dx*dy; t[6] += dy*dy; t[7] += dx*v; t[8] += dy*v; t[9] += v*v
    out = np.zeros((nl, 7))
    for k in range(nl):
        t = s[k]
        reg = 0.5 * t[0]
        a, b, c = t[4] + reg, t[5], t[6] + reg
        det = a * c - b * b
        gx, gy = (c * t[7] - b * t[8]) / det, (a * t[8] - b * t[7]) / det
        out[k, :5] = t[1], t[2], t[3], gx, gy
        out[k, 5] = np.sqrt(max(t[9] - gx * t[7] - gy * t[8], 0) / t[0])
        out[k, 6] = t[0]
    return out


@nb.njit(parallel=True, fastmath=True)
def lay(h, surf, lab, keys, cols, pl, tol, keep, step, tilt, open_, basis):
    """Replace cells of blocks that are planar enough (or that the hash keeps whole).
    `open_` marks cells still free to be split by the next, smaller family."""
    n, m = h.shape
    for y in nb.prange(n):
        for x in range(m):
            k = lab[y, x]
            if k < 0:
                continue
            key, p = keys[k], pl[k]
            if p[5] > tol * (0.5 + u01(key, 0)) and p[6] > 12:
                continue
            te, tn = tilt * (2 * u01(key, 16) - 1), tilt * (2 * u01(key, 32) - 1)
            gx, gy = p[3] + te * basis[0, 0] + tn * basis[0, 1], p[4] + te * basis[1, 0] + tn * basis[1, 1]
            L = np.sqrt(1 + (p[3]**2 + p[4]**2) / (basis[0, 0]**2 + basis[1, 0]**2))
            # A rib keeps its stand along the joint. Now and then a block has dropped out.
            out = 0.55 * (2 * u01(cols[k], 48) - 1) + 0.45 * (2 * u01(key, 48) - 1) - 1.1 * (u01(key, 8) > 0.88)
            plane = p[2] + gx * (x - p[0]) + gy * (y - p[1]) + step * min(L, 2.5) * out
            surf[y, x] = plane + keep * (h[y, x] - p[2] - p[3] * (x - p[0]) - p[4] * (y - p[1]))
            open_[y, x] = False


def blocks(h, rock, fr, lead, o):
    """Coarse to fine: a block whose measured face is flat stays one slab. The rest splits."""
    surf = h.copy()
    free = rock > 0.02
    base = gaussian_filter(h, 2)
    parent = np.zeros(h.shape, np.uint64)
    basis = fr[:, :2].T.copy()  # d(cell slope) per metre slope
    for lev, (size, tol) in enumerate(zip(o.sizes, o.tol)):
        sizes = size * np.array(o.shape)
        ids, col = block_ids(base, fr, lead, sizes, 200 + 10 * lev, parent)
        keys, first, lab = np.unique(ids[free], return_index=True, return_inverse=True)
        label = np.full(h.shape, -1, np.int64)
        label[free] = lab
        pl = fit(h, rock, label, len(keys))
        last = lev == len(o.sizes) - 1
        lay(h, surf, label, keys, col[free][first], pl, 1e9 if last else tol, o.keep, o.step * size**0.6, o.tilt, free, basis)
        print(f"blocks {size} m: {len(keys)}, still free {free.mean():.3f}", flush=True)
    return h + rock * (surf - h)


def load(src, window, level):
    x, y, count = window
    pi, pj = x - count // 2, y - count // 2
    s = 1 << (level - 21)
    h = oj.mosaic(oj.read_patch(src / f"L{level}.pages", level, pi * s, pj * s, count * s))
    return h, pi * s * P, pj * s * P


def generate(h, i, j, o):
    """Metres of change at L23 for a window whose first cell is (i, j)."""
    t = time.time()
    fr = hp.frame(23, i, j, len(h))
    slope = np.hypot(*slopes(gaussian_filter(h, 7), fr))
    rock = oj.smooth((slope - o.rock) / 0.35)
    lead = leading(gaussian_filter(h, 24), fr)
    s = blocks(h, rock, fr, lead, o)
    print(f"blocks {time.time()-t:.0f} s", flush=True)
    s22 = oj.reduce2(s)
    g, _, _, area = carve(s22, hp.frame(22, i // 2, j // 2, len(s22)), lead[::2, ::2], o)
    s = s + oj.expand(g - s22)
    print(f"carve {time.time()-t:.0f} s", flush=True)
    depth_of = rock * np.minimum(np.hypot(1, slope), 2.5)
    for k, (space, width, depth) in enumerate(o.cracks):
        s -= depth * depth_of * cleft_field(h, fr, lead, np.array([space, 1.7 * space]), width, 300 + 40 * k)
    dist, _ = metric(fr)
    s = relax(s, np.full_like(s, 5.0), rock, dist, N8, 3)
    print(f"cracks {time.time()-t:.0f} s", flush=True)
    edge = np.minimum(np.arange(len(h)), np.arange(len(h))[::-1])
    fade = oj.smooth((np.minimum.outer(edge, edge) - 32) / 200)
    return fade * (s - h)


def options(p):
    p.add_argument("--window", default="olympus", choices=WINDOWS)
    p.add_argument("--cleft", type=float, default=46, help="mean cleft spacing, m")
    p.add_argument("--cleft-width", type=float, default=7)
    p.add_argument("--notch", type=float, default=16)
    p.add_argument("--incise", type=float, default=0.25)
    p.add_argument("--steps", type=int, default=3)
    p.add_argument("--lift", type=float, default=60)
    p.add_argument("--sizes", type=float, nargs="+", default=[48, 22, 10, 4.5])
    p.add_argument("--tol", type=float, nargs="+", default=[1.2, 0.8, 0.5, 9])
    p.add_argument("--shape", type=float, nargs=3, default=[1.0, 2.6, 1.7])
    p.add_argument("--keep", type=float, default=0.25)
    p.add_argument("--step", type=float, default=0.45)
    p.add_argument("--rock", type=float, default=0.8, help="broad slope where rock starts")
    p.add_argument("--cracks", type=json.loads, default=[[17, 2.6, 4], [7, 1.4, 1.6]])
    p.add_argument("--tilt", type=float, default=0.2)


def build(src, out, o):
    index = json.loads((src / "index.json").read_text())
    if max(r["level"] for r in index["levels"]) != 23 or any("overlay" in r for r in index["levels"]):
        raise ValueError("Expected original terrain pages through L23")
    h, i, j = load(src, WINDOWS[o.window], 23)
    delta = generate(h, i, j, o)
    delta[np.abs(delta) < 1e-6] = 0
    regions = [(i, j, delta)]
    out.mkdir(parents=True, exist_ok=False)
    for row in sorted(index["levels"], key=lambda r: -r["level"]):
        level = row["level"]
        (out / row["file"]).symlink_to((src / row["file"]).resolve())
        if level < 17 and max(np.abs(d).max() for _, _, d in regions) < 0.001 * 2**(23 - level):
            continue
        overlay(src, out, row, regions)
        regions = [(a // 2, b // 2, coarser(d, a, b, level)) for a, b, d in regions]
    index.pop("checkpoints", None)
    index["study"] = dict(name="wasatch-rock", measured_source=src.name, **{k: v for k, v in vars(o).items() if k not in ("source", "out", "preview")})
    (out / "index.json").write_text(json.dumps(index, indent=1) + "\n")


def preview(src, out, o):
    out.mkdir(parents=True, exist_ok=True)
    h, i, j = load(src, WINDOWS[o.window], 23)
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
    names = {"olympus": ["vv014", "close"], "twin": ["vv009"], "lone": ["vv009"]}[o.window]
    new = h + generate(h, i, j, o)
    d = new - h
    print(f"rms change {d.std():.2f} max {np.abs(d).max():.1f} m", flush=True)
    for k in names:
        hp.view(new, 23, i, j, poses[k], out / f"{k}-new.jpg")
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
