"""Regenerate mountain landform under a height window: beds and joints set where the rock
gives way, water joins the weak lines into gullies, steep ground sheds debris that piles at
its feet. See docs/research/landform-amplification.md.

Seam-free by construction. Every operator reads a bounded neighbourhood (REACH cells), and
every field is a function of planet-fixed metres and integer hashes, so two windows that
overlap agree bit for bit inside their guards. Only + - * / and sqrt touch the heights.
"""
import argparse
import json
import time
from pathlib import Path

import numba as nb
import numpy as np
from scipy.ndimage import convolve1d

import build_pages as bp
import olympus_joints as oj
from olympus_formations import coarser, overlay

SEED = np.uint64(oj.SEED)
ORIGIN = (40.65, -111.77)  # planet-fixed tangent frame, metres east, north
A, E2 = 6378137.0, 0.0066943799901413165
P = oj.P
STEPS = 40         # upstream cells that drain to a point, per level
RELAX = 6
FEED, FALL = 40, 110  # debris steps with supply, and in all
REPOSE = 0.70      # rise over run of loose quartzite rubble, 35 degrees

# Unit normals (east, north, up) around Mount Olympus. Beds dip 52.7 degrees toward 340.1, from
# the lidar's planar facets and the UGS Sugar House map (scout-fracture). The joints are square
# to them: one across the strike, and one that dips gently out of the face and makes ledges.
_dip, _az = np.radians([52.7, 340.1])
_bed = np.array([np.sin(_az) * np.sin(_dip), np.cos(_az) * np.sin(_dip), np.cos(_dip)])
_cross = np.array([-np.cos(_az), np.sin(_az), 0.0])
SETS = np.array([_bed, _cross, np.cross(_cross, _bed)])
SETS[2] *= np.sign(SETS[2, 2])
N8 = np.array([[0, 1], [1, 0], [0, -1], [-1, 0], [1, 1], [1, -1], [-1, 1], [-1, -1]])


def _origin():
    la, lo = np.radians(ORIGIN)
    up = np.array([np.cos(la) * np.cos(lo), np.cos(la) * np.sin(lo), np.sin(la)])
    east = np.array([-np.sin(lo), np.cos(lo), 0.0])
    r = A / np.sqrt(1 - E2 * up[2] ** 2)
    return np.array([east, np.cross(up, east)]), np.array([r * up[0], r * up[1], r * (1 - E2) * up[2]])


BASIS, BASE = _origin()


@nb.njit(inline="always")
def place(i, j, n):
    """East, north metres of cell centre (i, j) on face 4 at a level with n cells per side."""
    s, t = (i + 0.5) / n, (j + 0.5) / n
    u = (4 * s * s - 1) / 3 if s >= 0.5 else (1 - 4 * (1 - s) * (1 - s)) / 3
    v = (4 * t * t - 1) / 3 if t >= 0.5 else (1 - 4 * (1 - t) * (1 - t)) / 3
    q = 1 / np.sqrt(1 + u * u + v * v)
    x, y, z = v * q, -q, -u * q
    r = A / np.sqrt(1 - E2 * z * z)
    x, y, z = r * x - BASE[0], r * y - BASE[1], r * (1 - E2) * z - BASE[2]
    return BASIS[0, 0]*x + BASIS[0, 1]*y + BASIS[0, 2]*z, BASIS[1, 0]*x + BASIS[1, 1]*y + BASIS[1, 2]*z


def jacobian(level):
    """Metres (east, north) per step in i and j at ORIGIN. One matrix per level, so windows
    agree. It drifts slowly with distance: see test_jacobian."""
    i, j = [int(v) for v in bp.latlon_to_cell(4, level, *ORIGIN)]
    c = np.array([place(i + a, j + b, 1 << level) for a, b in ((0, 0), (64, 0), (0, 64))])
    return ((c[1:] - c[0]) / 64).T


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
def noise3(x, y, z, fam):
    i, j, k = np.floor(x), np.floor(y), np.floor(z)
    x, y, z = x - i, y - j, z - k
    x, y, z = x * x * (3 - 2 * x), y * y * (3 - 2 * y), z * z * (3 - 2 * z)
    r = 0.0
    for c in range(8):
        a, b, d = c & 1, (c >> 1) & 1, c >> 2
        key = mix(mix(mix(np.int64(i) + a, fam), np.int64(j) + b), np.int64(k) + d)
        r += (x if a else 1 - x) * (y if b else 1 - y) * (z if d else 1 - z) * u01(key, 8)
    return 2 * r - 1


@nb.njit(inline="always")
def slab(q, fam):
    """Integer id of the irregular slab holding q (unit mean thickness), and the distances to
    its lower and upper face. A slab is 0.45 to 1.55 thick."""
    k = np.int64(np.floor(q))
    lo = k + 0.55 * u01(mix(k, fam), 4)
    if q < lo:
        k -= 1
        hi, lo = lo, k + 0.55 * u01(mix(k, fam), 4)
    else:
        hi = k + 1 + 0.55 * u01(mix(k + 1, fam), 4)
    return k, q - lo, hi - q


@nb.njit(parallel=True, cache=True)
def weakness(h, steep, i0, j0, n, size, fam, w, tread):
    """How far each point lies back from the face, 0..1, and how open its nearest joint is.
    One offset per bed and per joint block, so the relief is flat slabs with straight edges.
    `step` (metres) turns the even fall of a steep face into treads and risers along the third
    set. Setbacks that only change across a face pleat it like cloth. Ledges break the pleats."""
    back, crack, wander, step = np.empty_like(h), np.empty_like(h), np.empty_like(h), np.empty_like(h)
    for y in nb.prange(h.shape[0]):
        for x in range(h.shape[1]):
            e, m = place(i0 + x, j0 + y, n)
            z = h[y, x] - 2500
            q = 1 / (6 * size)
            bend = 0.5 * noise3(e * q, m * q, z * q, fam + 7)
            b, cut, key = 0.0, 0.0, np.uint64(fam)
            t = steep[y, x]
            step[y, x] = 0.0
            for a in range(3):
                c = (SETS[a, 0]*e + SETS[a, 1]*m + SETS[a, 2]*z) / (size * (1.0, 1.5, 2.2)[a]) + bend
                # Joints stop at the bed they meet, as bricks do.
                k, lo, hi = slab(c + (0.0, 1.0, 0.7)[a] * u01(key, 24), fam + a)
                own = mix(k, fam + a) if a == 0 else mix(mix(key, k), fam + a)
                b += w[a] * u01(own, 40)
                cut = max(cut, w[a] * max(0.0, 1 - min(lo, hi) * 5) * u01(own, 12))
                key = own
                if a == 2:
                    r = min(max((lo / (lo + hi) - 0.3) / 0.4, 0.0), 1.0)
                    live = min(max(1.0 + 1.5 * noise3(e * q, m * q, z * q, fam + 9), 0.0), 1.0)
                    step[y, x] = t * tread * live * (0.4 + 0.6 * u01(own, 20)) * 2.2 * size * (
                        (lo + hi) * r * r * (3 - 2 * r) - lo)
            back[y, x], crack[y, x] = b, cut
            q = 1.7 / size
            wander[y, x] = noise3(e * q, m * q, z * q, fam + 8)
    return back, crack, wander, step


def blur(h, times=1):
    """Binomial filter, 2 cells of reach each time."""
    for _ in range(times):
        for axis in (0, 1):
            h = convolve1d(h, np.array([1, 4, 6, 4, 1]) / 16, axis=axis, mode="nearest")
    return h


def slope(h, jac):
    dj, di = np.gradient(h)
    inv = np.linalg.inv(jac)
    e, m = di * inv[0, 0] + dj * inv[1, 0], di * inv[0, 1] + dj * inv[1, 1]
    return np.sqrt(e * e + m * m)


@nb.njit(parallel=True, cache=True)
def receivers(h, dist, rho=0.0, i0=0, j0=0):
    """Steepest lower neighbour (0..7) and its slope, or -1 in a pit. With rho, a hash per cell
    and direction decides between near equals, so flow on even slopes is not drawn to the
    eight grid directions (after Fairfield and Leymarie 1991, Rho8)."""
    n, m = h.shape
    to = np.full((n, m), -1, np.int8)
    fall = np.zeros((n, m))
    for y in nb.prange(1, n - 1):
        for x in range(1, m - 1):
            key, best = mix(mix(i0 + x, 77), j0 + y), 0.0
            for d in range(8):
                s = (h[y, x] - h[y + N8[d, 0], x + N8[d, 1]]) / dist[d]
                like = s * (1 - rho * (((key >> np.uint64(7 * d)) & np.uint64(127)) / 127.0))
                if like > best:
                    best, fall[y, x], to[y, x] = like, s, d
    return to, fall


@nb.njit(parallel=True, cache=True)
def upstream(to, steps):
    """Cells that reach each point in at most `steps` moves. Bounded on purpose: longer
    valleys are already in the survey, and a bound is what lets windows agree."""
    n, m = to.shape
    a = np.ones((n, m))
    for _ in range(steps):
        b = np.ones((n, m))
        for y in nb.prange(1, n - 1):
            for x in range(1, m - 1):
                for d in range(8):
                    yy, xx = y - N8[d, 0], x - N8[d, 1]
                    if to[yy, xx] == d:
                        b[y, x] += a[yy, xx]
        a = b
    return a


@nb.njit(parallel=True, cache=True)
def relax(h, limit, dist, steps):
    """Rock steeper than it can stand (rise over run, per cell) moves down. Conserves volume."""
    n, m = h.shape
    for _ in range(steps):
        g = h.copy()
        for y in nb.prange(1, n - 1):
            for x in range(1, m - 1):
                s = 0.0
                for d in range(8):
                    yy, xx = y + N8[d, 0], x + N8[d, 1]
                    drop = h[yy, xx] - h[y, x]
                    e = max(abs(drop) - 0.5 * (limit[y, x] + limit[yy, xx]) * dist[d], 0.0)
                    s += e if drop > 0 else -e
                g[y, x] += s / 10
        h = g
    return h


def distances(jac):
    return np.sqrt(((jac @ N8[:, ::-1].T) ** 2).sum(0))


def rockiness(h, jac):
    """0 on soil slopes, 1 on bare rock: steep over about 10 cells."""
    return oj.smooth((slope(blur(h, 3), jac) - 0.65) / 0.5)


def activity(h, cell, o):
    """How broken the ground already is, about 0 to 2. Detail follows it, so a quiet slab in
    the survey stays a slab and a shattered rib stays shattered (relief is self-similar here,
    research 05)."""
    r = h - blur(h, 2)
    rms = np.sqrt(blur(r * r, 8)) / cell
    return o.calm + (2 - o.calm) * rms / (rms + o.rough)


@nb.njit(parallel=True, cache=True)
def debris(h, supply, dist, feed, steps):
    """Metres of loose rock. Steep rock sheds `supply` per step; what is loose runs down the
    steepest way until it lies under the angle of repose, so chutes fill and spill as fans."""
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


def work(h, level, i, j, o, amount=1.0, loose=None):
    """Let beds, water and gravity work on h at its own spacing. Returns the new heights."""
    jac = jacobian(level)
    dist = distances(jac)
    cell = dist[0]
    rock = rockiness(h, jac)
    if loose is not None:
        rock *= 1 - oj.smooth(loose)
    share = amount * activity(h, cell, o)
    lean = slope(blur(h), jac)
    face = np.minimum(np.sqrt(1 + lean ** 2), o.face)
    back, crack, wander, step = weakness(h, oj.smooth((lean - 0.9) / 0.6), i, j, 1 << level, o.bed * cell, 1000 + 16 * level,
                                         np.array(o.sets), o.tread)
    g = h + rock * share * (step - cell * face * (o.retreat * back + o.joint * crack))
    # Soil has no planes. It is lumpy, more so where it is steep (research 05).
    g += (1 - rock) * o.lumps * cell * np.minimum(lean, 1) ** 2 * wander
    to, fall = receivers(g + o.wander * cell * rock * wander, dist, o.rho, i, j)
    # Stream power, E = K A^m S with m = 0.5. The implicit form keeps each cut above its outlet.
    power = o.incise * share * np.sqrt(upstream(to, STEPS)) * fall * (o.soil + (1 - o.soil) * rock) * (0.5 + crack)
    g -= cell * power / (1 + power)
    # Hard beds stand near vertical, weak ones lie back.
    g = relax(g, np.where(rock > 0.05, 1.2 + rock * (o.stand - 2.0 * back), 1.0), dist, RELAX)
    d = g - h
    return h + d - blur(d, o.hold)


def reach(o):
    """Guard cells one call of work() needs, at its own spacing."""
    return STEPS + RELAX + 24 + 2 * o.hold


def amplify(h, level, i, j, levels, o, amount=1.0, loose=None):
    """`levels` octaves of landform under window h, whose first cell is (i, j) at `level`."""
    for _ in range(levels):
        h, level, i, j = oj.expand(h), level + 1, 2 * i, 2 * j
        loose = None if loose is None else oj.expand(loose)
        h = work(h, level, i, j, o, amount, loose)
    return h


def guard(levels, o):
    """Cells at the finest level that still depend on what lies outside the window."""
    g = 0
    for _ in range(levels):
        g = 2 * (g + 2) + reach(o)
    return g


def massif(h, level, i, j, o):
    """Couloirs, ribs and fans, at about 5 m (L21). Run it once over a whole range: it is
    cheap, and its guard (massif_guard) is wide. Returns the change and the loose rock, m."""
    g = work(h, level, i, j, o, o.massif)
    jac = jacobian(level)
    shed = o.shed * oj.smooth((slope(g, jac) - 1.0) / 0.6)
    loose = blur(debris(g, shed, distances(jac), FEED, FALL))
    return g + loose - h, loose


def massif_guard(o):
    return reach(o) + 2 * FALL + 3


def refine(h, level, i, j, change, loose, o, levels):
    """Lidar window h at `level` (L23), with massif's change and loose rock brought to the
    same cells, taken `levels` finer. Returns heights and the lidar alone, both at the end."""
    g = work(h + change, level, i, j, o, o.repair, loose)
    g = amplify(g, level, i, j, levels, o, 1.0, loose)
    for _ in range(levels):
        h = oj.expand(h)
    return g, h


def regenerate(h, level, i, j, o, levels=2):
    """Both stages on one window (i and j divisible by 4), for previews and small windows."""
    d, loose = massif(oj.reduce2(oj.reduce2(h)), level - 2, i // 4, j // 4, o)
    d, loose = [oj.expand(oj.expand(a)) for a in (d, loose)]
    return refine(h, level, i, j, d, loose, o, levels)[0], loose


class Options:
    """Lengths are in cells of the level being made, because relief here is self-similar from
    1 to 256 m (research 05). Fitted by rebuilding 1.2 m lidar from its own 9.6 m average."""
    bed = 4.2        # mean bed thickness
    sets = (0.45, 0.4, 0.15)  # share of the setback from beds, upright joints, ledge joints
    retreat = 0.9    # setback between the hardest and weakest block
    joint = 0.45     # depth of open joints
    face = 2.0       # most that steepness may stretch a setback vertically
    tread = 0.3      # how flat ledges lie on steep faces: 0.3 fits the lidar, 0.8 is a bold cliff
    incise = 0.015   # stream power on rock
    soil = 2.0       # its strength on soil, which gives way more easily than rock
    wander = 0.29    # height noise that bends flow lines off the grid directions
    rho = 0.7        # how freely flow picks between near equal ways down
    lumps = 0.35     # height of soil lumps on a 45 degree slope
    stand = 6.1      # rise over run the hardest bed can hold
    rough = 0.66     # local relief at which activity is half way
    calm = 0.16      # activity of a perfectly quiet face
    hold = 3         # binomial passes: the change keeps no trend longer than this
    massif = 0.6     # share of full strength on the 5 m survey
    repair = 0.6     # and on the 1 m survey, which has lost 30% of its 2 to 4 m relief
    shed = 0.02      # m of rubble per step from bare cliff

    def __init__(self, **k):
        for a, v in k.items():
            if not hasattr(self, a):
                raise TypeError(a)
            setattr(self, a, v)


def fade(n, skip=16, width=256):
    """Ramp from 0 at the rim of a study window to 1 inside it."""
    u = np.arange(n) + 0.5
    return oj.smooth((np.minimum(u, n - u) - skip) / width)


def change(src, window, o, levels, tile=4, say=print):
    """Metres of change over a window (L21 page centre x, y and even width) at every level from
    L23 up to L23+levels. Tiles only bound the memory: any tile size gives the same bits."""
    x, y, count = window
    pi, pj = x - count // 2, y - count // 2
    pad = -(-massif_guard(o) // P) + 1
    h = oj.mosaic(oj.read_patch(src / "L21.pages", 21, pi - pad, pj - pad, count + 2 * pad))
    d21, loose21 = massif(h, 21, (pi - pad) * P, (pj - pad) * P, o)
    say("massif done")
    # Guard at L23, in whole L21 pages. The two subdivisions of d21 read 2 cells more each.
    fine = -(-guard(levels, o) >> levels) + reach(o) + 8
    ring = -(-fine // (4 * P))
    out = [np.zeros((count * 4 * P << k,) * 2, np.float32) for k in range(levels + 1)]
    ramp = fade(count * 4 * P << levels, 16 << levels, 256 << levels)
    for ty in range(0, count, tile):
        for tx in range(0, count, tile):
            q, r, m = pi + tx - ring, pj + ty - ring, tile + 2 * ring
            h = oj.mosaic(oj.read_patch(src / "L23.pages", 23, 4 * q, 4 * r, 4 * m))
            a, b = (ty - ring + pad) * P, (tx - ring + pad) * P
            d, loose = [oj.expand(oj.expand(v[a:a + m * P, b:b + m * P])) for v in (d21, loose21)]
            g, base = refine(h, 23, 4 * q * P, 4 * r * P, d, loose, o, levels)
            c = ring * 4 * P << levels
            v = (g - base)[c:-c, c:-c]
            for k in range(levels, -1, -1):
                u, w = [t * 4 * P << k for t in (ty, tx)]
                n = min(v.shape[0], out[k].shape[0] - u), min(v.shape[1], out[k].shape[1] - w)
                if k == levels:
                    v = v[:n[0], :n[1]] * np.outer(ramp[u:u + n[0]], ramp[w:w + n[1]])
                    v[np.abs(v) < 1e-3] = 0
                out[k][u:u + n[0], w:w + n[1]] = v[:n[0], :n[1]]
                v = oj.reduce2(v)
        say(f"{min(ty + tile, count)} of {count} page rows")
    return pi, pj, out


def build(src, out, window, o, levels, change=change, name="landform"):
    """A page directory that links the source and overlays the regenerated mountain."""
    index = json.loads((src / "index.json").read_text())
    if max(r["level"] for r in index["levels"]) != 23 or any("overlay" in r for r in index["levels"]):
        raise ValueError("Expected original terrain pages through L23")
    t = time.time()
    pi, pj, d = change(src, window, o, levels, say=lambda s: print(f"{time.time() - t:.0f} s: {s}", flush=True))
    out.mkdir(parents=True, exist_ok=False)
    # New finer pages, only where something changed. They hold lidar plus change.
    x, y, count = window
    h = oj.mosaic(oj.read_patch(src / "L23.pages", 23, 4 * pi, 4 * pj, 4 * count)).astype(np.float32)
    b = bp.BORDER
    for k in range(1, levels + 1):
        h, s, keys = oj.expand(h), 4 << k, {}
        for r in range(1, count * s - 1):
            for c in range(1, count * s - 1):
                sl = np.s_[r * P - b:(r + 1) * P + b, c * P - b:(c + 1) * P + b]
                if d[k][sl].any():
                    keys[bp.FACE, pi * s + c, pj * s + r] = sl
        index["levels"].append(bp.write_samples(out, f"L{23 + k}.pages", 23 + k, list(keys),
                                                lambda key: h[keys[key]].astype(np.float64) + d[k][keys[key]]))
    del h
    regions = [(4 * pi * P, 4 * pj * P, d[0].astype(np.float64))]
    for row in sorted(index["levels"], key=lambda r: -r["level"]):
        level = row["level"]
        if level > 23:
            continue
        (out / row["file"]).symlink_to((src / row["file"]).resolve())
        if level < 17 and np.abs(regions[0][2]).max() < 0.001 * 2 ** (23 - level):
            continue
        overlay(src, out, row, regions)
        regions = [(a // 2, c // 2, coarser(v, a, c, level)) for a, c, v in regions]
    index.pop("checkpoints", None)
    index["study"] = dict(name=name, measured_source=src.name, window=list(window), levels=levels,
                          options={k: getattr(o, k) for k in vars(type(o)) if not k.startswith("_")})
    (out / "index.json").write_text(json.dumps(index, indent=1) + "\n")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("source", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("--window", type=int, nargs=3, default=[936, 8475, 10], help="L21 page centre x y and even width")
    p.add_argument("--levels", type=int, default=1, help="levels past L23; each costs 4x the pages")
    p.add_argument("--set", type=json.loads, default={}, help='options as JSON, e.g. {"tread": 0.5}')
    a = p.parse_args()
    build(a.source, a.out, a.window, Options(**a.set), a.levels)
