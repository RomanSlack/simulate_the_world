"""Regenerate mountain landform under a height window: beds and joints set where the rock
gives way, water joins the weak lines into gullies, steep ground sheds debris that piles at
its feet. See docs/research/landform-amplification.md.

Seam-free by construction. Every operator reads a bounded neighbourhood (REACH cells), and
every field is a function of planet-fixed metres and integer hashes, so two windows that
overlap agree bit for bit inside their guards. Only + - * / and sqrt touch the heights.
"""
import numba as nb
import numpy as np
from scipy.ndimage import convolve1d

import build_pages as bp
import olympus_joints as oj

SEED = np.uint64(oj.SEED)
ORIGIN = (40.65, -111.77)  # planet-fixed tangent frame, metres east, north
A, E2 = 6378137.0, 0.0066943799901413165
P = oj.P
STEPS = 40         # upstream cells that drain to a point, per level
RELAX = 6
FEED, FALL = 40, 110  # debris steps with supply, and in all
REPOSE = 0.70      # rise over run of loose quartzite rubble, 35 degrees

# Unit normals (east, north, up) of the beds and two joint sets around Mount Olympus, as
# read from the lidar by terrain-a (wasatch_rock.py). Beds first.
SETS = np.array([[-0.53, 0.77, 0.37], [0.95, 0.31, 0.05], [0.21, -0.30, 0.93]])
SETS /= np.linalg.norm(SETS, axis=1)[:, None]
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
    """Integer id of the irregular slab holding q (unit mean thickness), and the distance to
    its nearest face. A slab is 0.45 to 1.55 thick."""
    k = np.int64(np.floor(q))
    lo = k + 0.55 * u01(mix(k, fam), 4)
    if q < lo:
        k -= 1
        hi, lo = lo, k + 0.55 * u01(mix(k, fam), 4)
    else:
        hi = k + 1 + 0.55 * u01(mix(k + 1, fam), 4)
    return k, min(q - lo, hi - q)


@nb.njit(parallel=True)
def weakness(h, i0, j0, n, size, fam, w):
    """How far each point lies back from the face, 0..1, and how open its nearest joint is.
    One offset per bed and per joint block, so the relief is flat slabs with straight edges."""
    back, crack, wander = np.empty_like(h), np.empty_like(h), np.empty_like(h)
    for y in nb.prange(h.shape[0]):
        for x in range(h.shape[1]):
            e, m = place(i0 + x, j0 + y, n)
            z = h[y, x] - 2500
            q = 1 / (6 * size)
            bend = 0.5 * noise3(e * q, m * q, z * q, fam + 7)
            b, cut, key = 0.0, 0.0, np.uint64(fam)
            for a in range(3):
                c = (SETS[a, 0]*e + SETS[a, 1]*m + SETS[a, 2]*z) / (size * (1.0, 1.5, 2.2)[a]) + bend
                # Joints stop at the bed they meet, as bricks do.
                k, d = slab(c + (u01(key, 24) if a else 0.0), fam + a)
                own = mix(k, fam + a) if a == 0 else mix(mix(key, k), fam + a)
                b += w[a] * u01(own, 40)
                cut = max(cut, w[a] * max(0.0, 1 - d * 5) * u01(own, 12))
                if a == 0:
                    key = own
            back[y, x], crack[y, x] = b, cut
            q = 1.7 / size
            wander[y, x] = noise3(e * q, m * q, z * q, fam + 8)
    return back, crack, wander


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


@nb.njit(parallel=True)
def receivers(h, dist):
    """Steepest lower neighbour (0..7), or -1 in a pit."""
    n, m = h.shape
    to = np.full((n, m), -1, np.int8)
    fall = np.zeros((n, m))
    for y in nb.prange(1, n - 1):
        for x in range(1, m - 1):
            for d in range(8):
                s = (h[y, x] - h[y + N8[d, 0], x + N8[d, 1]]) / dist[d]
                if s > fall[y, x]:
                    fall[y, x], to[y, x] = s, d
    return to, fall


@nb.njit(parallel=True)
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


@nb.njit(parallel=True)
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


@nb.njit(parallel=True)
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
    face = np.minimum(np.sqrt(1 + slope(blur(h), jac) ** 2), 3)
    back, crack, wander = weakness(h, i, j, 1 << level, o.bed * cell, 1000 + 16 * level, np.array(o.sets))
    g = h - rock * share * cell * face * (o.retreat * back + o.joint * crack)
    to, fall = receivers(g + o.wander * cell * wander, dist)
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


def regenerate(h, level, i, j, o, levels=2):
    """The step for a lidar window at `level` (L23, i and j divisible by 4). Returns heights
    `levels` finer and the loose rock there."""
    d, loose = massif(oj.reduce2(oj.reduce2(h)), level - 2, i // 4, j // 4, o)
    h = h + oj.expand(oj.expand(d))
    loose = oj.expand(oj.expand(loose))
    h = work(h, level, i, j, o, o.repair, loose)
    h = amplify(h, level, i, j, levels, o, 1.0, loose)
    for _ in range(levels):
        loose = oj.expand(loose)
    return h, loose


class Options:
    bed = 5.0        # mean bed thickness, cells
    sets = (0.5, 0.3, 0.2)
    retreat = 1.2    # cells
    joint = 0.8
    incise = 0.05
    soil = 0.05
    wander = 0.25    # cells of height noise that bends flow lines off the grid directions
    rough = 0.25     # local relief, cells, at which activity is half way
    calm = 0.1
    stand = 5.0
    massif = 0.5     # share of full strength on the 5 m survey
    repair = 0.4     # and on the 1 m survey, which has lost 30% of its 2 to 4 m relief
    shed = 0.02      # m of rubble per step from bare cliff
    hold = 8         # binomial passes: the generated change keeps no trend longer than this

    def __init__(self, **k):
        for a, v in k.items():
            if not hasattr(self, a):
                raise TypeError(a)
            setattr(self, a, v)
