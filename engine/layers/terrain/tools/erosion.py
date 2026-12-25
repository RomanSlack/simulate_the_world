"""Erode the survey heights through a remembered rock mass (ADR 0173).

The rock is a solid field: dipping beds of hashed strength, cut by hashed joints, asked at the
height where the surface stands now. Water cuts with stream power above a threshold, rock
steeper than its block can hold fails, and the debris runs down, fills chutes and builds fans.
Gullies that branch, chutes that join, ledges on strong beds and fans at the feet follow from
that. A smooth correction holds everything longer than about 60 m to the survey.

Runs from coarse to fine (2.4, 1.2, 0.6 m). Only + - * / sqrt and floor touch the heights, and
they are rounded to 1/1024 m before every routing decision, so the discrete choices repeat for
the same window and machine. Two overlapping windows do NOT agree inside: the hold and the flow
area read far. Make a page set in one window, or let the ramps blend fixed windows.
"""
import argparse
import hashlib
import json
import time
from pathlib import Path

import numba as nb
import numpy as np
from scipy.ndimage import gaussian_filter, grey_opening, maximum_filter

import landform as lf
import olympus_joints as oj
from landform import N8, bp, mix, noise3, slab, u01

P = oj.P
FAM = 7300
# Two steep joint families read from the lidar's furrows (wasatch_rock.py). Chutes follow them.
JOINTS = np.array([[0.95, 0.31, 0.05], [0.10, 0.97, 0.15]])
JOINTS /= np.linalg.norm(JOINTS, axis=1)[:, None]
BED, LEDGE = lf.SETS[0], lf.SETS[2]


class Options:
    hold = 50.0      # wavelength, m, where the survey keeps half of its say
    steps = (30, 30, 8)   # per level: L22, L23, L24
    water = 0.018    # stream power, m per step at slope 1 and 1 m^2, on the weakest rock
    toll = 0.12      # m per step that a trickle must beat
    fail = 0.5       # share of the oversteep height that falls per step
    stand = 5.5      # rise over run of the strongest block, above the weakest
    weak = 0.45      # and of the weakest
    beds = (38.0, 11.0, 3.4)     # thickness, m
    joints = (44.0, 15.0, 5.0)   # spacing, m
    ledges = (31.0, 9.5, 3.1)    # spacing of the joint that dips gently out of the face, m
    bedding = 0.45   # how much of a block's strength the weak foot of a bed may take
    ledge = 0.95     # how much of a block's strength its weak foot may take
    repose = 0.67    # loose quartzite, 34 degrees
    settle = 0.35    # share of the room for debris that fills per step
    soil = 0.12      # activity where the survey shows soil
    quiet = 0.10     # and on slabs that are smooth in the survey
    calm = (0.6, 0.8)  # survey roughness, m, where a slab ends, and the width of the change
    crack = 5.0      # m that frost opens the weakest joints at the end
    even = 0.30      # smoothing along the contour per step, cells^2: walls hold together sideways
    rough = 0.12     # hashed start roughness, share of a cell

    blocks = ()      # joint blocks on top: size m, unevenness, share, such as [[8, 0.35, 0.9]]

    def __init__(self, **k):
        for a, v in k.items():
            if not hasattr(self, a):
                raise TypeError(a)
            setattr(self, a, v)


@nb.njit(parallel=True, cache=True)
def coordinates(i0, j0, n, size):
    e, m = np.empty((size, size)), np.empty((size, size))
    for y in nb.prange(size):
        for x in range(size):
            e[y, x], m[y, x] = lf.place(i0 + x, j0 + y, n)
    return e, m


@nb.njit(inline="always")
def parting(t, key):
    """0..1: how weak the foot of a bed is at height t (0..1) in it. Some beds have none."""
    wide = 0.25 + 0.3 * u01(key, 6)
    return min(1.0, 1.7 * u01(key, 28)) * min(1.0, max(0.0, 3 * (1 - t / wide)))


@nb.njit(parallel=True, cache=True)
def rock(h, active, east, north, cell, beds, joints, ledges, bedding, ledge, stand, weak):
    """Erodibility (about 0.05 to 3) and the slope each point can hold, at height h."""
    kay, lim = np.empty(h.shape, np.float32), np.empty(h.shape, np.float32)
    for y in nb.prange(h.shape[0]):
        for x in range(h.shape[1]):
            if active[y, x] < 0.13:  # soil and quiet slabs: one middling, sound rock
                kay[y, x], lim[y, x] = 0.1, 0.5 * stand
                continue
            e, m, z = east[y, x], north[y, x], h[y, x] - 2500
            b = BED[0] * e + BED[1] * m + BED[2] * z
            b += 9 * noise3(e / 150, m / 150, z / 150, FAM) + 2 * noise3(e / 31, m / 31, z / 31, FAM + 1)
            s, total, key, seam = 0.0, 0.0, np.uint64(FAM), 0.0
            for a in range(3):
                if beds[a] < 2.5 * cell:
                    break
                k, lo, hi = slab(b / beds[a], FAM + 10 + a)
                own = mix(k, FAM + 10 + a)
                w = (0.45, 0.33, 0.22)[a]
                s, total = s + w * u01(own, 20), total + w
                q = 1 / (3 * beds[a])
                run = min(max(0.3 + 1.6 * noise3(e * q, m * q, z * q + 64 * u01(own, 8), FAM + 80 + a), 0.0), 1.0)
                seam = max(seam, bedding * run * parting(lo / (lo + hi), own))
                if a == 1:
                    key = own
            s /= total
            # The gentle joint splits beds into courses with a weak foot. Each runs a limited way.
            c = LEDGE[0] * e + LEDGE[1] * m + LEDGE[2] * z
            c += 5 * noise3(e / 90, m / 90, z / 90, FAM + 2)
            for a in range(3):
                if ledges[a] < 2.5 * cell:
                    break
                q = 1 / (3 * ledges[a])
                k, lo, hi = slab(c / ledges[a] + (0.6 * u01(key, 40) if a else 0.0), FAM + 70 + a)
                own = mix(k, FAM + 70 + a)
                run = min(max(0.75 + 1.6 * noise3(e * q, m * q, z * q + 64 * u01(own, 8), FAM + 76 + a), 0.0), 1.0)
                seam = max(seam, ledge * run * parting(lo / (lo + hi), own))
            open_ = 0.0
            for f in range(2):
                c = JOINTS[f, 0] * e + JOINTS[f, 1] * m + JOINTS[f, 2] * z
                for a in range(3):
                    gap = joints[a]
                    if gap < 5 * cell:
                        break
                    q = 1 / (2.5 * gap)
                    c2 = c + 0.12 * gap * noise3(e * q, m * q, z * q, FAM + 20 + 3 * f + a)
                    # Smaller joints stop at the bed they meet.
                    c2 += gap * u01(key, 24 + 8 * f) if a else 0.0
                    k, lo, hi = slab(c2 / gap, FAM + 30 + 3 * f + a)
                    near = k if lo < hi else k + 1
                    j = mix(near, FAM + 40 + 3 * f + a)
                    live = min(max(0.4 + 1.8 * noise3(e * q, m * q, z * q + u01(j, 8) * 64, FAM + 50 + f), 0.0), 1.0)
                    wide = max(0.05 * gap, 0.8 * cell) * (0.5 + u01(j, 30))
                    force = u01(j, 12)
                    open_ = max(open_, force * force * live * max(0.0, 1 - min(lo, hi) * gap / wide) * (1.0, 0.8, 0.6)[a])
                    if a == 1:  # every joint block has its own strength
                        s += 0.16 * (u01(mix(mix(key, k), FAM + 60 + f), 16) - 0.5)
            # Sound quartzite, broken by thin weak partings and open joints.
            s = min(max(0.6 + 0.8 * (s - 0.3), 0.55), 1.0) * (1 - seam)
            kay[y, x] = 0.02 + 0.35 * (1 - s) * (1 - s) + 2.2 * open_
            lim[y, x] = weak + stand * s * s * (1 - 0.75 * open_)
    return kay, lim


@nb.njit(cache=True)
def order_of(to):
    """Cells from the outlets up."""
    n, m = to.shape
    out = np.empty(n * m, np.int32)
    k = 0
    for y in range(n):
        for x in range(m):
            if to[y, x] < 0:
                out[k] = y * m + x
                k += 1
    i = 0
    while i < k:
        c = out[i]
        i += 1
        y, x = c // m, c % m
        for d in range(8):
            yy, xx = y - N8[d, 0], x - N8[d, 1]
            if 0 <= yy < n and 0 <= xx < m and to[yy, xx] == d:
                out[k] = yy * m + xx
                k += 1
    return out[:k]


@nb.njit(cache=True)
def erode(z, d, to, order, kay, lim, live, dist, cell2, water, toll, fail, repose, settle):
    """One step on bedrock z and loose rock d, in place."""
    n, m = z.shape
    area, load = np.full(z.shape, cell2, np.float32), np.zeros(z.shape, np.float32)
    for i in range(len(order) - 1, -1, -1):
        y, x = order[i] // m, order[i] % m
        t = to[y, x]
        if t >= 0:
            area[y + N8[t, 0], x + N8[t, 1]] += area[y, x]
    for i in range(len(order)):
        y, x = order[i] // m, order[i] % m
        t = to[y, x]
        if t < 0:
            continue
        r = z[y + N8[t, 0], x + N8[t, 1]] + d[y + N8[t, 0], x + N8[t, 1]]
        drop = z[y, x] + d[y, x] - r
        if drop <= 0:
            continue
        run = dist[t]
        flow = np.sqrt(area[y, x]) * live[y, x] * water / run
        # Loose rock washes out first, at a fixed ease. What is left of the step works on rock.
        soft = min(d[y, x], max(0.0, flow / (1 + flow) * drop - toll))
        d[y, x] -= soft
        drop -= soft
        f = flow * kay[y, x]
        cut = max(0.0, f / (1 + f) * drop - toll)
        over = drop - cut - lim[y, x] * run
        if over > 0:
            cut += fail * live[y, x] * over
            slide = min(d[y, x], cut)
            d[y, x] -= slide
            z[y, x] -= cut - slide
        else:
            z[y, x] -= cut
        load[y, x] = soft + 1.3 * cut
    for i in range(len(order) - 1, -1, -1):
        y, x = order[i] // m, order[i] % m
        t = to[y, x]
        q = load[y, x]
        if q <= 0:
            continue
        if t < 0:
            if 0 < y < n - 1 and 0 < x < m - 1:  # a pit fills to its lip
                lip = 1e30
                for a in range(8):
                    yy, xx = y + N8[a, 0], x + N8[a, 1]
                    lip = min(lip, z[yy, xx] + d[yy, xx])
                d[y, x] += min(q, max(0.0, lip + 0.05 - z[y, x] - d[y, x]))
            continue
        yy, xx = y + N8[t, 0], x + N8[t, 1]
        # Big flows carry debris over gentler ground than dry rubble would cross.
        rest = repose / (1 + area[y, x] / 6e4)
        room = z[yy, xx] + d[yy, xx] + rest * dist[t] - z[y, x] - d[y, x]
        lay = min(q, settle * max(0.0, room))
        d[y, x] += lay
        load[yy, xx] += q - lay
    return area


@nb.njit(parallel=True, cache=True)
def slump(z, d, dist, repose):
    """Loose rock steeper than repose spreads to all lower sides, so cones are round."""
    n, m = z.shape
    g = d.copy()
    for y in nb.prange(2, n - 2):
        for x in range(2, m - 2):
            for a in range(8):
                yy, xx = y + N8[a, 0], x + N8[a, 1]
                e = z[y, x] + d[y, x] - z[yy, xx] - d[yy, xx]
                if e > 0:
                    g[y, x] -= min(d[y, x], max(0.0, e - repose * dist[a])) / 9
                else:
                    g[y, x] += min(d[yy, xx], max(0.0, -e - repose * dist[a])) / 9
    return g


@nb.njit(parallel=True, cache=True)
def contour(z, d, kay, live, amount):
    """Smooth bedrock along the contour only. Flow lines are blind to their neighbours, so
    without it every one of them cuts its own flute. Ledges, which run along the contour, stay."""
    n, m = z.shape
    out = z.copy()
    for y in nb.prange(2, n - 2):
        for x in range(2, m - 2):
            if d[y, x] > 0.3:
                continue
            gx, gy = z[y, x + 1] - z[y, x - 1], z[y + 1, x] - z[y - 1, x]
            g = np.sqrt(gx * gx + gy * gy)
            if g < 1e-6:
                continue
            tx, ty, mean = gy / g, -gx / g, 0.0
            for s in (-1.0, 1.0):
                u, v = x + s * tx, y + s * ty
                i, j = int(u), int(v)
                a, b = u - i, v - j
                mean += 0.5 * ((1 - b) * ((1 - a) * z[j, i] + a * z[j, i + 1]) + b * ((1 - a) * z[j + 1, i] + a * z[j + 1, i + 1]))
            out[y, x] += amount * live[y, x] * 0.25 / (0.25 + kay[y, x]) * (mean - z[y, x])
    return out


def low(h, sigma):
    """Gaussian of `sigma` cells, on a grid thinned until that is about 4 cells."""
    k = 0
    while sigma > 8 and len(h) % 4 == 0:
        h, sigma, k = oj.reduce2(h), sigma / 2, k + 1
    h = gaussian_filter(h, sigma, mode="nearest")
    for _ in range(k):
        h = oj.expand(h)
    return h


def snap(h):
    return np.rint(h * 1024) / 1024


def soilless(h, jac, cell):
    """0 on soil slopes, 1 on bare rock: steep over about 12 m."""
    return oj.smooth((lf.slope(gaussian_filter(h, 6 / cell), jac) - 0.72) / 0.35)


def broken(h, jac, cell):
    """Local roughness of the survey in metres, across the slope: scales under about 12 m."""
    r = h - gaussian_filter(h, 5 / cell)
    return np.sqrt(gaussian_filter(r * r, 14 / cell) / (1 + lf.slope(gaussian_filter(h, 6 / cell), jac) ** 2))


def simulate(z, d, target, level, i, j, o, steps, say=lambda s: None):
    """Erode one level. z bedrock, d loose rock, target the survey at this spacing."""
    jac = lf.jacobian(level)
    dist, cell2 = lf.distances(jac), abs(np.linalg.det(jac))
    cell = np.sqrt(cell2)
    east, north = coordinates(i, j, 1 << level, len(z))
    live = o.quiet + (1 - o.quiet) * oj.smooth((broken(target, jac, cell) - o.calm[0]) / o.calm[1])
    rocky = soilless(target, jac, cell)
    live = (o.soil * (1 - rocky) + rocky * live).astype(np.float32)
    sigma = 0.1874 * o.hold / cell  # a Gaussian passes half at 5.34 sigma
    # The time step follows the cell: finer levels only add what fits in the time left.
    for t in range(steps):
        if t % 5 == 0:
            kay, lim = rock(z, live, east, north, cell, np.array(o.beds), np.array(o.joints),
                            np.array(o.ledges), o.bedding, o.ledge, o.stand, o.weak)
        z, d = snap(z), snap(d)
        to, _ = lf.receivers(z + d, dist, 0.55, i + 7919 * t, j)
        erode(z, d, to, order_of(to), kay, lim, live, dist, cell2, o.water, o.toll, o.fail, o.repose, o.settle)
        z = contour(z, d, kay, live, o.even)
        d = slump(z, d, dist, o.repose)
        # Uplift: the broad mountain stays the survey's.
        z += low(target - z - d, sigma)
    say(f"L{level}: {steps} steps, loose rock on {100 * float((d > 0.3).mean()):.0f}%")
    return z, d, kay, live


@nb.njit(parallel=True, cache=True)
def dither(i0, j0, size, fam):
    out = np.empty((size, size))
    for y in nb.prange(size):
        for x in range(size):
            out[y, x] = 2 * u01(mix(mix(i0 + x, fam), j0 + y), 20) - 1
    return out


def grow(h, level, i, j, o, levels, say=lambda s: None):
    """Erode a window of survey heights h (first cell (i, j) at `level`) one level coarser
    first, then here, then `levels` finer. Returns heights, survey and loose rock at the end."""
    survey = [oj.reduce2(h), h]
    for _ in range(levels):
        survey.append(oj.expand(survey[-1]))
    lev, i, j = level - 1, i // 2, j // 2
    z, d = survey[0].copy(), np.zeros_like(survey[0])
    for k, s in enumerate(survey):
        if k:
            before = z + d
            lev, i, j, d = lev + 1, 2 * i, 2 * j, np.maximum(oj.expand(d), 0)
            # What this level's survey knows beyond the coarser one stays on top of the change.
            z = s + oj.expand(before - survey[k - 1]) - d
        cell = np.sqrt(abs(np.linalg.det(lf.jacobian(lev))))
        z = z + o.rough * cell * dither(i, j, len(z), FAM + lev)
        z, d, kay, live = simulate(z, d, s, lev, i, j, o, o.steps[k], say)
    # Frost opens the joints last, so they stay thin and dark: erodibility above 0.4 is a joint.
    z -= o.crack * np.clip((kay - 0.4) / 1.4, 0, 1) * live
    # Lone horns fall: nothing stands more than 3 m higher over its surroundings than it did.
    h, size = z + d, int(8 / cell) * 2 + 1
    proud = [a - grey_opening(a, size) for a in (h, survey[-1])]
    h -= np.maximum(proud[0] - maximum_filter(proud[1], size) - 3, 0)
    return h, survey[-1], d


def stats(h, level, crop=0):
    """Numbers to hold against lidar: slopes, drainage and relief per octave."""
    if crop:
        h = h[crop:-crop, crop:-crop]
    h = h[: len(h) // 32 * 32, : len(h) // 32 * 32]
    jac = lf.jacobian(level)
    s = np.degrees(np.arctan(lf.slope(h, jac)))
    to, _ = lf.receivers(h, lf.distances(jac), 0.0, 0, 0)
    up = lf.upstream(to, 60)
    stream = up >= 24
    # A junction is a stream cell fed by two or more stream cells: branching per stream length.
    fed = np.zeros(h.shape)
    for q, (dy, dx) in enumerate(N8):
        fed += np.roll((to == q) & stream, (dy, dx), (0, 1))
    steep = s > 40
    out = dict(slope=[round(float(v), 1) for v in np.percentile(s, [10, 50, 90, 99])],
               over60=round(float((s > 60).mean()), 3), drained=round(float((up >= 8).mean()), 3),
               junctions=round(float(((fed >= 2) & stream & steep).sum() / max(1, (stream & steep).sum())), 4))
    octaves = []
    a = h
    for k in range(5):
        b = oj.reduce2(a)
        octaves.append(round(float((a - np.repeat(np.repeat(b, 2, 0), 2, 1))[steep[::1 << k, ::1 << k]].std()), 3))
        a = b
    out["relief"] = octaves
    return out


def window(src, w, level=23):
    x, y, count = w
    s = 1 << (level - 21)
    pi, pj = (x - count // 2) * s, (y - count // 2) * s
    return oj.mosaic(oj.read_patch(src / f"L{level}.pages", level, pi, pj, count * s)), pi * P, pj * P


def change(src, w, o, levels, say=print):
    """Metres of change over the window at L23 up to L23+levels, zero at its rim."""
    h, i, j = window(src, w)
    if o.blocks:
        # Erosion makes the large form down to 1.2 m, joint blocks (ADR 0092) break the faces.
        import wasatch_rock as wr
        p = argparse.ArgumentParser()
        wr.options(p)
        form, base, _ = grow(h, 23, i, j, o, 0, say)
        q = p.parse_args(["--notch", "0", "--incise", "0", "--deepen", "0", "--blocks", json.dumps(o.blocks)])
        d, form = wr.generate(form, i, j, q)
        new, base = form + d, oj.expand(base)
    else:
        new, base, _ = grow(h, 23, i, j, o, levels, say)
    ramp = lf.fade(len(new), 16 << levels, 200 << levels)
    d = (new - base) * np.outer(ramp, ramp)
    d[np.abs(d) < 1e-3] = 0
    out = [d]
    for _ in range(levels):
        out.insert(0, oj.reduce2(out[0]))
    return i // (4 * P), j // (4 * P), [a.astype(np.float32) for a in out]


def heldout(src, w, o, say=print):
    """Hide the lidar under 9.6 m, erode three octaves back, and compare with what was hidden."""
    h, i, j = window(src, w)
    c = 160
    coarse = oj.reduce2(oj.reduce2(oj.reduce2(h)))
    plain = oj.expand(coarse)
    o.steps = (20, 40, 40, 20)
    new, cubic, _ = grow(plain, 21, i // 4, j // 4, o, 2)
    say("window", w)
    for name, a in (("lidar", h), ("cubic", cubic), ("eroded", new)):
        say(f"{name:7s}", json.dumps(stats(a, 23, c)))


def preview(src, out, w, o, levels, views):
    import height_preview as hp
    out.mkdir(parents=True, exist_ok=True)
    t = time.time()
    say = lambda s: print(f"{time.time() - t:.0f} s: {s}", flush=True)
    h, i, j = window(src, w)
    new, base, loose = grow(h, 23, i, j, o, levels, say)
    c = 200 << levels
    print(f"rms {(new - base)[c:-c, c:-c].std():.2f} m, max {np.abs(new - base)[c:-c, c:-c].max():.1f} m")
    print("survey", json.dumps(stats(base, 23 + levels, c)))
    print("eroded", json.dumps(stats(new, 23 + levels, c)), flush=True)

    def ground(lat, lon):
        for lev in (23, 21, 19):
            a, b = bp.latlon_to_cell(4, lev, lat, lon)
            try:
                p = oj.read_patch(src / f"L{lev}.pages", lev, int(a // P), int(b // P), 1)
                return float(p[0, 0, int(b % P) + bp.BORDER, int(a % P) + bp.BORDER])
            except ValueError:
                pass
        raise ValueError("no ground")
    poses = hp.poses(ground)
    for k in views:
        for name, a in (("new", new), ("old", base)):
            if name == "new" or not (out / f"{k}-old.jpg").exists():
                hp.view(a, 23 + levels, i << levels, j << levels, poses[k], out / f"{k}-{name}.jpg")
    np.save(out / "new.npy", new.astype(np.float32))
    say("views")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("source", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("--window", type=int, nargs=3, default=[936, 8475, 10], help="L21 page centre x y and even width")
    p.add_argument("--levels", type=int, default=1, help="levels past L23")
    p.add_argument("--set", type=json.loads, default={}, help='options as JSON, such as {"water": 0.01}')
    p.add_argument("--preview", nargs="+", metavar="VIEW", help="grey CPU stills only: air close vv014")
    p.add_argument("--heldout", action="store_true", help="statistics against hidden lidar only")
    a = p.parse_args()
    if a.heldout:
        heldout(a.source, a.window, Options(**a.set))
    elif a.preview:
        preview(a.source, a.out, a.window, Options(**a.set), a.levels, a.preview)
    else:
        lf.build(a.source, a.out, a.window, Options(**a.set), a.levels, change, "erosion")
        # Tell two sets apart: checksums of what was made, and of the code that made it.
        index = json.loads((a.out / "index.json").read_text())
        sha = lambda f: hashlib.sha256(f.read_bytes()).hexdigest()
        index["study"]["code"] = {f: sha(Path(__file__).with_name(f)) for f in ("erosion.py", "landform.py", "wasatch_rock.py")}
        index["study"]["sha256"] = {f.name: sha(f) for f in sorted(a.out.glob("*.pages")) if not f.is_symlink()}
        (a.out / "index.json").write_text(json.dumps(index, indent=1) + "\n")
