"""Does water run downhill? The same question for the lidar and for landform generators.

    python drainage.py lidar OUT.json              measure the lidar, set the limits on fit windows, check test windows
    python drainage.py forms OUT.json NAME [..]    lay landforms/NAME.rs (one or more, summed by weight) on the coarse
                                                   surface of the test windows and compare with the lidar there
      --lidar LIDAR.json     limits from the first command
      --site FILE.rs         another site.rs (to try a different zero_mean)
      --work DIR             scratch; --src DIR landforms folder

A window is 512 m on a side. Its coarse surface is the lidar's mean over 32 m squares (the size of a level-18
cell), joined by a cubic spline. The refined surface is the lidar itself, or coarse + relief. Both are read at
spacings of 16, 8, 4, 2 and 1 m (block means), because every level of detail must drain.

 pit_share   share of cells more than 0.1 m under the lowest way out (priority flood from the window's edge)
 pits_ha     such pits per hectare
 pit_mm      water those pits hold, mm over the whole window
 pit_max     deepest pit, m
 Coarse channels are the lines of the coarse surface that collect 1 ha or more. Every 8 m along them the lowest
 point across the channel (16 m to each side) is taken on the refined surface:
 dam01/dam03 share of those points where water must rise more than 0.1 m / 0.3 m to get on
 kept        share whose water, followed 64 m down, is still within 16 m of a coarse channel
"""
import argparse
import heapq
import json
import pathlib
import re
import subprocess
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor

import numba as nb
import numpy as np
from scipy import ndimage

sys.path.insert(0, str(pathlib.Path(__file__).parent))
from landform_stats import load, octaves, slopes  # noqa: E402

N, CELL, PAD, STEP = 512, 32, 4, 2  # window, coarse square, coarse squares around it, spacing of the forms (m)
LEVELS = (16, 8, 4, 2, 1)
KEYS = ("pits_ha", "pit_share", "pit_mm", "pit_max", "dam01", "dam03", "lost")
CLASSES = ((0, 3), (3, 10), (10, 20), (20, 30), (30, 40), (40, 90))
HERE = pathlib.Path(__file__).parent
LIDAR = pathlib.Path("/root/l6/lidar")


@nb.njit(cache=True, nogil=True)
def flood(h):
    """Height of the lowest way out of every cell, and the neighbour that leads there."""
    ny, nx = h.shape
    f = np.full(h.shape, np.inf)
    to = np.full(ny * nx, -1, np.int64)
    done = np.zeros(h.shape, np.bool_)
    order = np.empty(ny * nx, np.int64)
    q = [(0.0, 0)]
    q.pop()
    for y in range(ny):
        for x in range(nx):
            if y == 0 or x == 0 or y == ny - 1 or x == nx - 1:
                f[y, x] = h[y, x]
                heapq.heappush(q, (f[y, x], y * nx + x))
    k = 0
    while q:
        v, c = heapq.heappop(q)
        y, x = c // nx, c % nx
        if done[y, x]:
            continue
        done[y, x] = True
        order[k] = c
        k += 1
        for dy in (-1, 0, 1):
            for dx in (-1, 0, 1):
                a, b = y + dy, x + dx
                if (dy or dx) and 0 <= a < ny and 0 <= b < nx and not done[a, b]:
                    w = max(v, h[a, b])
                    if w < f[a, b]:
                        f[a, b] = w
                        heapq.heappush(q, (w, a * nx + b))
                        to[a * nx + b] = c
    # Where the ground falls by itself, water takes the steepest way; the flood's way only out of pits.
    for y in range(1, ny - 1):
        for x in range(1, nx - 1):
            best, at = 0.0, -1
            for dy in (-1, 0, 1):
                for dx in (-1, 0, 1):
                    if dy or dx:
                        s = (f[y, x] - f[y + dy, x + dx]) / (1.4142135 if dy and dx else 1.0)
                        if s > best:
                            best, at = s, (y + dy) * nx + x + dx
            if at >= 0:
                to[y * nx + x] = at
    return f, to, order


@nb.njit(cache=True, nogil=True)
def collect(to, order, shape, a0):
    a = np.full(shape[0] * shape[1], a0)
    for k in range(order.size - 1, -1, -1):
        c = order[k]
        if to[c] >= 0:
            a[to[c]] += a[c]
    return a.reshape(shape)


@nb.njit(cache=True, nogil=True)
def follow(to, c, steps, nx, stop):
    """Cell reached after walking `steps` cells down, -1 past the window's edge or on `stop`."""
    d = 0.0
    while d < steps:
        n = to[c]
        if n < 0:
            return -1
        d += 1.4142135 if (n // nx != c // nx and n % nx != c % nx) else 1.0
        c = n
    return c


@nb.njit(cache=True, nogil=True)
def stations(z, f, to, chan_y, chan_x, dir_y, dir_x, near, r):
    """For each channel point: rise needed to get on, and whether its water stays with the channel."""
    ny, nx = z.shape
    rise = np.full(chan_y.size, np.nan)
    kept = np.full(chan_y.size, np.nan)
    m = int(np.ceil(16 / r))
    for k in range(chan_y.size):
        best, at = np.inf, -1
        for t in range(-2 * m, 2 * m + 1):
            y = int(np.floor((chan_y[k] + 0.5 + t * 0.5 * r * dir_x[k]) / r))
            x = int(np.floor((chan_x[k] + 0.5 - t * 0.5 * r * dir_y[k]) / r))
            if 0 <= y < ny and 0 <= x < nx and z[y, x] < best:
                best, at = z[y, x], y * nx + x
        if at < 0:
            continue
        rise[k] = f[at // nx, at % nx] - z[at // nx, at % nx]
        e = follow(to, at, 64 / r, nx, 0)
        if e >= 0:
            kept[k] = 1.0 if near[int((e // nx + 0.5) * r), int((e % nx + 0.5) * r)] <= 16 + r / 2 else 0.0
    return rise, kept


@nb.njit(cache=True, nogil=True)
def foot(to, order, base):
    """Hands every cell the height of the channel its water reaches; `base` is NaN off the channels."""
    for c in order:
        if np.isnan(base[c]):
            base[c] = base[to[c]] if to[c] >= 0 else -1e9
    return base


def blocks(h, r):
    n = h.shape[0] // r
    return h.reshape(n, r, n, r).mean((1, 3)) if r > 1 else h


def basis():
    """Cubic B-spline at every metre of a window: value, first and second derivative per metre, as N x M matrices."""
    x = (np.arange(N) + .5) / CELL - .5 + PAD
    i, t = np.floor(x).astype(int), np.modf(x)[0]
    b = np.zeros((3, N, N // CELL + 2 * PAD))
    w = [[(1 - t) ** 3, 3 * t ** 3 - 6 * t ** 2 + 4, -3 * t ** 3 + 3 * t ** 2 + 3 * t + 1, t ** 3],
         [-3 * (1 - t) ** 2, 9 * t ** 2 - 12 * t, -9 * t ** 2 + 6 * t + 3, 3 * t ** 2],
         [6 * (1 - t), 18 * t - 12, -18 * t + 6, 6 * t]]
    for d in range(3):
        for k in range(4):
            b[d, np.arange(N), i - 1 + k] = w[d][k] / 6 / CELL ** d
    return b


B, D1, D2 = basis()


class Coarse:
    """The level-18 surface of a window and what a Site is told about it. `m`: means of 32 m squares, padded."""

    def __init__(self, m):
        c = ndimage.spline_filter(m, order=3, mode="nearest")
        self.h = B @ c @ B.T
        self.gx, self.gy = B @ c @ D1.T, -(D1 @ c @ B.T)  # east, north; rows run south
        hxx, hyy, hxy = B @ c @ D2.T, D2 @ c @ B.T, -(D1 @ c @ D1.T)
        g2 = np.maximum(self.gx ** 2 + self.gy ** 2, 1e-9)
        self.slope = np.sqrt(g2)
        self.along = (hxx * self.gx ** 2 + 2 * hxy * self.gx * self.gy + hyy * self.gy ** 2) / g2
        self.across = hxx + hyy - self.along
        f, to, order = flood(self.h)
        self.area = collect(to, order, self.h.shape, 1.0)
        chan = self.area >= 1e4
        self.near = ndimage.distance_transform_edt(~chan) if chan.any() else np.full(chan.shape, 1e9)
        y, x = np.nonzero(chan)
        k = ((y + x) % 8 == 0) & (np.minimum(np.minimum(y, x), N - 1 - np.maximum(y, x)) >= 16)
        self.cy, self.cx = y[k].astype(float), x[k].astype(float)
        # Direction of the channel: where its water is 16 m further.
        nxt = np.array([follow(to, c, 16, N, 0) for c in (y[k] * N + x[k])], np.int64)
        gy, gx = self.gy[y[k], x[k]], self.gx[y[k], x[k]]
        dy = np.where(nxt >= 0, nxt // N - y[k], gy)
        dx = np.where(nxt >= 0, nxt % N - x[k], -gx)
        L = np.maximum(np.hypot(dy, dx), 1e-9)
        self.dy, self.dx = dy / L, dx / L
        # Height above the channel this water reaches.
        base = foot(to, order, np.where(chan, self.h, np.nan).ravel()).reshape(self.h.shape)
        self.above = np.where(base > -1e8, np.maximum(self.h - base, 0), 50.0)  # no channel in the window: a guess


def measure(co, h, levels=LEVELS, spacing=1):
    out = {}
    for r in levels:
        z = blocks(h, r // spacing).astype(np.float64)
        f, to, _ = flood(z)
        d = f - z
        rise, kept = stations(z, f, to, co.cy, co.cx, co.dy, co.dx, co.near, r)
        ok = np.isfinite(rise)
        out[r] = dict(pits_ha=ndimage.label(d > .1, np.ones((3, 3)))[1] / (d.size * r * r / 1e4), pit_share=float((d > .1).mean()), pit_mm=float(d[d > .1].sum() / d.size * 1000),
                      pit_max=float(d.max()), n=int(ok.sum()),
                      dam01=float((rise[ok] > .1).mean()) if ok.any() else None,
                      dam03=float((rise[ok] > .3).mean()) if ok.any() else None,
                      lost=float(1 - np.nanmean(kept)) if np.isfinite(kept).any() else None)
    return out


def windows(per_class, seed=48):
    """Windows on the 32 m grid with their padding, spread over files, slope classes and both splits."""
    rng = np.random.default_rng(seed)
    files = [(p, "1m") for p in sorted((LIDAR / "usgs_3dep_1m").glob("*.tif"))]
    files += [(p, p.stem.rsplit("_", 2)[0]) for p in sorted((LIDAR / "ugrc_wasatch_2013_0p5m").glob("*_*_*.tif"))]
    P = N + 2 * PAD * CELL

    def one(job):
        path, kind = job
        h, dx, e0, n0 = load(path)
        k = int(round(1 / dx))
        got = []
        if kind == "1m":
            tries = rng_for[path].integers(0, 1 << 30, (600, 2))
        else:
            tries = np.array([[0, 0]])
        for a, b in tries:
            e = int(np.ceil(e0 / 32) * 32) + int(a) % max(1, int((h.shape[1] / k - P - 32) // 32 + 1)) * 32
            n = int(np.floor(n0 / 32) * 32) - int(b) % max(1, int((h.shape[0] / k - P - 32) // 32 + 1)) * 32
            if kind != "1m":  # 1 km tile: the middle
                e += (h.shape[1] // k - P) // 64 * 32
                n -= (h.shape[0] // k - P) // 64 * 32
            x, y = int(round((e - e0) / dx)), int(round((n0 - n) / dx))
            w = h[y:y + P * k, x:x + P * k]
            if w.shape != (P * k, P * k) or not np.isfinite(w).all():
                continue
            w = blocks(w.astype(np.float64), k)
            i = w[PAD * CELL:-PAD * CELL, PAD * CELL:-PAD * CELL]
            flat = (np.abs(np.diff(i, axis=0))[:, :-1] < 5e-4) & (np.abs(np.diff(i, axis=1))[:-1] < 5e-4)
            if flat.mean() > .01:  # water, levelled by the survey
                continue
            m = blocks(w, CELL)
            s = np.degrees(np.arctan(np.median(np.hypot(*np.gradient(m, CELL)))))
            c = next(j for j, (_, t) in enumerate(CLASSES) if s < t)
            ce, cn = e + P / 2, n - P / 2
            split = "test" if (int(ce // 1000) + int(cn // 1000)) % 3 == 0 else "fit"
            if kind == "1m" and sum(g["cls"] == c and g["split"] == split for g in got) >= per_class:
                continue
            if any(abs(g["e"] - ce) < N and abs(g["n"] - cn) < N for g in got):
                continue
            got.append(dict(e=ce, n=cn, west=e + PAD * CELL, north=n - PAD * CELL, split=split, cls=c, kind=kind,
                            slope=float(s), m=m, h=i, file=path.name))
        return got

    rng_for = {p: np.random.default_rng([seed, i]) for i, (p, _) in enumerate(files)}
    with ThreadPoolExecutor(2) as ex:
        return [w for g in ex.map(one, files) for w in g]


def pool(rows, r, key):
    """Quantiles over windows, and the mean over all of them."""
    v = np.array([w["m"][r][key] for w in rows if w["m"][r][key] is not None])
    return [float(np.quantile(v, q)) for q in (.5, .9)] + [float(v.mean())] if v.size else None


GATED, GATE_LEVELS, GROUP = ("pit_share", "dam01", "lost"), (4, 2), 4
FLOOR = dict(pit_share=.002, dam01=.01, lost=.02)  # differences this small are not worth a fault


def added(w, r, k):
    """What refinement adds to the faults of the coarse surface itself (it has pits too: dams, roads, narrow gaps)."""
    a, b = w["m"][r][k], w["coarse"][r][k]
    return None if a is None or b is None else a - b


def group_means(rows, r, k, draws=4000):
    v = np.array([x for w in rows if (x := added(w, r, k)) is not None])
    rng = np.random.default_rng(48)
    return v[rng.integers(0, v.size, (draws, GROUP))].mean(1) if v.size > 2 else None


def limits(rows):
    """THE PROPERTY. Refinement may add no more pits, dams and lost water than the lidar does: the mean of four
    windows of a slope class stays under what four real fit windows drawn at random stay under 95 times in 100."""
    out = {}
    for c in range(len(CLASSES)):
        g = [w for w in rows if w["cls"] == c and w["split"] == "fit"]
        out[c] = {r: {k: max(float(np.quantile(m, .95)), FLOOR[k]) for k in GATED if (m := group_means(g, r, k)) is not None}
                  for r in GATE_LEVELS}
    return out


def verdict(rows, lim):
    """Numbers over the limit, for a group of windows of one slope class."""
    bad = []
    for r in GATE_LEVELS:
        for k in GATED:
            v = [x for w in rows if (x := added(w, r, k)) is not None]
            if v and k in lim[r] and np.mean(v) > lim[r][k]:
                bad.append(f"{k}@{r}m {np.mean(v):.3f}>{lim[r][k]:.3f}")
    return bad


def table(rows, title, r=1):
    print(f"\n{title}, spacing {r} m: mean over windows (90% window)")
    print(f"{'slope':>7} {'split':>5} {'win':>3} " + " ".join(f"{k:>15}" for k in KEYS))
    for c, (a, b) in enumerate(CLASSES):
        for sp in ("fit", "test"):
            g = [w for w in rows if w["cls"] == c and w["split"] == sp]
            if g:
                p = [pool(g, r, k) for k in KEYS]
                print(f"{a:>3}-{b:<3} {sp:>5} {len(g):>3} " + " ".join(f"{'-':>15}" if q is None else f"{q[2]:7.3f}({q[1]:6.3f})" for q in p))


FORMS_DIR = pathlib.Path(__file__).parent.parent / "src/landforms"


def build(names, src, site, work):
    """The generators, unchanged but for their `mod site`, linked to one site.rs whose zero_mean does nothing: the
    mean is taken out once, after the blend. Returns the names that compile; the others are named with their error."""
    work.mkdir(parents=True, exist_ok=True)
    s = site.read_text()
    a = s.index("/// Takes the mean of `f` over the level-18 cell")
    b = s.index("/// The numbers a generator and the lidar are compared by")
    (work / "site.rs").write_text(f"{s[:a]}pub fn zero_mean(s: &Site, f: impl Fn(&Site) -> f32) -> f32 {{ f(s) }}\n{s[b:]}")
    rustc = ["rustc", "--edition", "2024", "-Awarnings"]
    lib = ["--extern", "site=libsite.rlib"]
    subprocess.run(rustc + ["-O", "--crate-type", "rlib", "--crate-name", "site", "site.rs", "-o", "libsite.rlib"], cwd=work, check=True)
    form = "type Form = (&'static str, fn(&site::Site, [u32; 4]) -> f32, fn(&site::Site) -> f32);\n"
    good, mods = [], ""
    for x in names:
        t = (src / f"{x}.rs").read_text()
        t = re.sub(r'(#\[cfg\(not\(feature = "in_crate"\)\)\]\s*)?(#\[path = "site.rs"\]\s*)?(#\[cfg[^\n]*\]\s*)?(pub )?mod site;', "", t)
        t = re.sub(r"\b(super|self|crate)::site\b", "site", t)
        (work / f"{x}.rs").write_text(t)
        m = f'#[path = "{x}.rs"] mod {x};\n'
        if re.search(r"pub fn raw\(", t):
            m += f"use {x}::raw as {x}_raw;\n"
        else:
            m += f"fn {x}_raw(s: &Site, seed: [u32; 4]) -> f32 {{ {x}::relief(s, seed).dh }}\n"
        (work / "try.rs").write_text(f'use site::*;\n{m}{form}pub const F: Form = ("{x}", {x}_raw, {x}::weight);\n')
        r = subprocess.run(rustc + lib + ["--crate-type", "lib", "--emit=metadata", "try.rs"], cwd=work, capture_output=True, text=True)
        if r.returncode:
            print(f"left out: {x}:", next((q for q in r.stderr.splitlines() if q.startswith("error")), "?"))
            continue
        good, mods = good + [x], mods + m
    mods += form + "const FORMS: &[Form] = &[" + ", ".join(f'("{x}", {x}_raw, {x}::weight)' for x in good) + "];\n"
    (work / "main.rs").write_text((HERE / "drainage_forms.rs").read_text().replace("/*FORMS*/", mods))
    subprocess.run(rustc + lib + ["-O", "main.rs", "-o", "drainage_forms"], cwd=work, check=True)
    return good


def fields(co, w, ground):
    """What a Site is told, 10 floats per place. Area and cliff come from the 32 m squares, without steps."""
    f, to, order = flood(w["m"])
    area = np.log(collect(to, order, w["m"].shape, float(CELL * CELL)))
    g = np.hypot(*np.gradient(w["m"], CELL))
    top = np.where(g > np.tan(np.radians(40)), w["m"], -1e9)
    r = int(500 / CELL)
    y, x = np.mgrid[-r:r + 1, -r:r + 1]
    cliff = np.maximum(ndimage.maximum_filter(top, footprint=y * y + x * x <= r * r, mode="nearest") - w["m"], 0)
    p = (np.arange(N) + .5) / CELL - .5 + PAD
    p = np.meshgrid(p, p, indexing="ij")
    line = lambda v: ndimage.map_coordinates(v, p, order=1)
    deg = np.degrees(np.arctan(co.slope))
    rock = np.clip((deg - 35) / 10, 0, 1)
    if ground == "best":
        gr = np.full(deg.shape, -1.)
    else:  # by slope and landform: quartzite over 38 degrees, colluvium, alluvium under 10, lake beds under 2
        gr = np.where(deg > 38, 0., np.where(deg > 10, 5., np.where(deg > 2, 6., 7.)))
    f = np.stack([co.h, co.gx, co.gy, co.along, co.across, np.exp(line(area)), co.above, line(cliff), rock, gr], -1)
    return f[STEP // 2::STEP, STEP // 2::STEP]


def lay(ks, w, fl, work):
    """Raw height and weight of every form in `ks`, on a 2 m grid."""
    a, b = (work / f"{w['id']}.{'_'.join(map(str, ks))}.{e}" for e in ("in", "out"))
    a.write_bytes(fl.astype("<f4").tobytes())
    subprocess.run([work / "drainage_forms", ",".join(map(str, ks)), a, b, str(w["west"]), str(w["north"]), "1"], check=True)
    o = np.fromfile(b, "<f4").reshape(N // STEP, N // STEP, len(ks), 2).astype(np.float64)
    return o[..., 0], o[..., 1]


def take_mean(h, how):
    """`h` without the means of its 32 m cells. bump: site.rs zero_mean. spline: form-sum, a quadratic B-spline with
    those means. banks: cuts keep their depth; what stands above them is raised or lowered, up to twice or down to
    a tenth, and only then are the cuts scaled."""
    if how == "none":
        return h
    n, c = h.shape[0], CELL // STEP
    m, t = blocks(h, c), (np.arange(n) + .5) / c
    if how == "spline":
        z = ndimage.spline_filter(np.pad(m, PAD, mode="edge"), order=3, mode="nearest")  # (1, 4, 1) / 6 are its cell means
        i, u, q = t.astype(int), t % 1, np.zeros((n, m.shape[0] + 2 * PAD))
        for k, v in enumerate(((1 - u) ** 2 / 2, .75 - (u - .5) ** 2, u ** 2 / 2)):
            q[np.arange(n), i - 1 + k + PAD] = v
        return h - q @ z @ q.T
    up = lambda v: v.repeat(c, 0).repeat(c, 1)
    u = t % 1
    if how == "bump":
        k = 30 * u ** 2 * (1 - u) ** 2
        return h - up(m) * np.outer(k, k)
    k = np.clip(np.minimum(u, 1 - u) / .2, 0, 1)
    k = np.outer(*[k * k * (3 - 2 * k)] * 2)
    r = np.hypot(h, up(.5 * blocks(np.abs(h), c)) * k + 1e-9)
    a, b = (r + h) / 2, (r - h) / 2  # above, cut
    p, q = blocks(k * a, c) + 1e-9, blocks(k * b, c) + 1e-9
    x = np.clip(-m / p, -.9, 1)
    y = np.clip((-m - x * p) / q, -1, .95)
    return h + k * (up(x) * a + up(y) * b)


def keep_falling(h, fl, reach=2.0):
    """The help for channels, before the mean is taken out. A wave of height a and length l along a channel of slope S
    dams it when 2 pi a / l > S. Where 0.3 to 1 ha drain through a place, heights are bent softly under reach x S
    (reach = l / 2 pi for l of about 12 m) + 0.05 m. Elsewhere nothing changes. One square root per place."""
    slope, area = np.hypot(fl[..., 1], fl[..., 2]), fl[..., 5]
    t = np.clip((np.log(area) - np.log(3e3)) / np.log(1e4 / 3e3), 0, 1)
    c, most = t * t * (3 - 2 * t), reach * slope + .05
    return h * (1 - c) + c * h / np.sqrt(1 + (h / most) ** 2)


def forms(a, ws, threads):
    """One row per window, set and way to take the mean out: each generator alone, the blend, the blend without each."""
    work = pathlib.Path(a.work)
    a.names = a.names if a.built else build(a.names, pathlib.Path(a.src), pathlib.Path(a.site), work)
    al, lock = list(range(a.blend)), threading.Lock()

    def run(w):
        co = Coarse(w["m"])
        base, h0 = measure(co, co.h, GATE_LEVELS), blocks(co.h, STEP)
        res = []

        def row(x, h, wt, hows, fl):
            for how in hows:
                dh = h / np.maximum(wt, 1)
                dh = take_mean(keep_falling(dh, fl) if how == "falling" else dh, "spline" if how == "falling" else how)
                res.append({k: w[k] for k in ("e", "n", "split", "cls", "slope", "file")} | dict(
                    form=x, mean=how, weight=float(wt.mean()), m=measure(co, h0 + dh, GATE_LEVELS, STEP), coarse=base,
                    rms=float(dh.std()), nan=int(np.isnan(dh).sum()), cell_mean=float(np.abs(blocks(dh, CELL // STEP)).max())))
        if not a.blend:
            fl = fields(co, w, "best")
            for k, x in enumerate(a.names):
                raw, wt = lay([k], w, fl, work)
                if wt.mean() > .2:
                    row(x, (raw * wt)[..., 0], wt[..., 0], a.mean, fl)
        else:
            fl = fields(co, w, "rule")
            raw, wt = lay(al, w, fl, work)
            at = {x: wt[..., k] for k, x in enumerate(a.names[:a.blend])}  # as the table ALL in landforms/mod.rs weighs them
            if "flatirons" in at:
                at["flatirons"] *= fl[..., 9] == 0
            for x, y in (("fans", "chutes"), ("ribs", "flatirons")):
                if x in at and y in at:
                    at[x] *= 1 - at[y]
            wr, s = raw * wt, wt.sum(-1)
            row("ALL", wr.sum(-1), s, a.mean, fl)
            for k, x in enumerate(a.names[:a.blend]):
                if len(al) > 1 and wt[..., k].mean() > .1:
                    row(f"-{x}", wr.sum(-1) - wr[..., k], s - wt[..., k], a.mean[:1], fl)
                    res[-1]["share"] = float(wt[..., k].mean())
        with lock, open(a.out + "l", "a") as f:  # each window is saved the moment it is done
            f.write(json.dumps(res) + "\n")
        return res
    with ThreadPoolExecutor(threads) as ex:
        return [r for g in ex.map(run, ws) for r in g]


def chosen(per, heights=True):
    """The windows, kept on the pod's disk after the first reading (that takes a minute). Forms need no lidar heights."""
    c = pathlib.Path(f"/root/l6/bind-drainage/windows{per}.npz")
    if c.exists():
        z = np.load(c, allow_pickle=False)
        rows = [r | dict(m=m) for r, m in zip(json.loads(str(z["rows"])), z["m"])]
        return [r | dict(h=h.astype(np.float64)) for r, h in zip(rows, z["h"])] if heights else rows
    ws = windows(per)
    for i, w in enumerate(ws):
        w["id"] = i
    np.savez(c, m=np.array([w["m"] for w in ws]), h=np.array([w["h"] for w in ws], np.float32),
             rows=json.dumps([{k: v for k, v in w.items() if k not in "mh"} for w in ws]))
    return ws


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("what", choices=["lidar", "forms"])
    ap.add_argument("out")
    ap.add_argument("names", nargs="*")
    ap.add_argument("--per", type=int, default=6, help="windows per file, slope class and split")
    ap.add_argument("--threads", type=int, default=2)
    ap.add_argument("--lidar", default="/root/l6/bind-drainage/lidar.json")
    ap.add_argument("--src", default=str(FORMS_DIR))
    ap.add_argument("--site", default=str(FORMS_DIR / "site.rs"))
    ap.add_argument("--work", default="/root/l6/bind-drainage/work")
    ap.add_argument("--mean", nargs="+", choices=["none", "bump", "spline", "banks", "falling"], default=["spline"])
    ap.add_argument("--blend", type=int, default=0, help="blend the first so many names, and leave each out in turn; 0: every form alone")
    ap.add_argument("--built", action="store_true", help="the program in --work is already built from these names")
    ap.add_argument("--split", default="test")
    ap.add_argument("--classes", nargs="+", type=int, default=list(range(len(CLASSES))), help="slope classes, 0 is flattest")
    ap.add_argument("--count", type=int, default=4, help="forms: windows per slope class")
    a = ap.parse_args()
    t0 = time.time()
    flood(np.zeros((8, 8)))
    ws = chosen(a.per, a.what == "lidar")
    print(f"{len(ws)} windows read, {time.time() - t0:.0f} s", flush=True)
    if a.what == "forms":
        L = json.load(open(a.lidar))
        for w in L["rows"]:
            for k in ("m", "coarse"):
                w[k] = {int(r): v for r, v in w[k].items()}
        L["limits"] = limits(L["rows"])
        pick = lambda g: [g[i] for i in np.linspace(0, len(g) - 1, min(a.count, len(g))).astype(int)]  # over all files
        ws = sorted((q for c in a.classes for q in enumerate(pick([w for w in ws if w["cls"] == c and w["split"] == a.split]))), key=lambda q: q[0])
        ws = [w for _, w in ws]
        rows = forms(a, ws, a.threads)
        json.dump(rows, open(a.out, "w"))
        print("Added to the coarse surface at 2 m, limit in brackets. OVER: past a limit at 2 or 4 m.")
        for x in a.names + ["ALL"] + [f"-{x}" for x in a.names]:
            for c, cl in enumerate(CLASSES):
                for how in a.mean:
                    g = [r for r in rows if r["form"] == x and r["cls"] == c and r["mean"] == how]
                    if not g:
                        continue
                    bad = verdict(g, L["limits"][c])
                    f = lambda k: np.mean([v for r in g if (v := added(r, STEP, k)) is not None] or [np.nan])
                    print(f"{x:>12} {cl[0]:>2}-{cl[1]:<2} {how:>6} {'OVER' if bad else 'ok  '} win {len(g)} weight {np.mean([r['weight'] for r in g]):.2f} "
                          f"rms {np.mean([r['rms'] for r in g]):.2f} m " + "  ".join(
                              f"{k} {f(k):.3f}({L['limits'][c][STEP].get(k, np.nan):.3f})" for k in GATED)
                          + f"  pits/ha {f('pits_ha'):.2f} deepest {max(r['m'][STEP]['pit_max'] for r in g):.1f} m"
                          + f"  cell mean {max(r['cell_mean'] for r in g):.2f}" + (" NAN" if any(r["nan"] for r in g) else ""))
        print(f"{time.time() - t0:.0f} s")
        sys.exit()

    def run(w):
        co = Coarse(w["m"])
        return {k: w[k] for k in ("e", "n", "split", "cls", "kind", "slope", "file")} | dict(
            m=measure(co, w["h"]), coarse=measure(co, co.h), slopes=list(map(float, slopes(w["h"], 1))), octaves=octaves(w["h"]))
    with ThreadPoolExecutor(a.threads) as ex:
        rows = list(ex.map(run, ws))
    for r in (1, 4, 16):
        table(rows, "LIDAR", r)
    table([w | dict(m=w["coarse"]) for w in rows], "COARSE alone", 1)
    lim = limits(rows)
    print("\nLimits (fit) and share of random groups of 4 windows that stay under them")
    for c, cl in enumerate(CLASSES):
        for sp in ("fit", "test"):
            g = [w for w in rows if w["split"] == sp and w["cls"] == c]
            m = {(r, k): group_means(g, r, k) for r in GATE_LEVELS for k in GATED}
            print(f"{cl[0]:>3}-{cl[1]:<2} {sp:>4} {len(g):>3}  " + "  ".join(
                f"{k}@{r} <{lim[c][r][k]:.3f} mean {v.mean():.3f} {np.mean(v <= lim[c][r][k]):4.0%}"
                for (r, k), v in m.items() if v is not None and k in lim[c][r]))
    json.dump(dict(rows=rows, limits=lim), open(a.out, "w"))
    print(f"{time.time() - t0:.0f} s")
