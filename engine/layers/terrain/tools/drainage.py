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
import time
from concurrent.futures import ThreadPoolExecutor

import numba as nb
import numpy as np
from scipy import ndimage

sys.path.insert(0, str(pathlib.Path(__file__).parent))
from landform_stats import load, octaves, slopes  # noqa: E402

N, CELL, PAD = 512, 32, 4
LEVELS = (16, 8, 4, 2, 1)
KEYS = ("pit_share", "pit_mm", "pit_max", "dam01", "dam03", "lost")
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


class Coarse:
    """The level-18 surface of a window and what a Site is told about it. `m`: means of 32 m squares, padded."""

    def __init__(self, m):
        x = (np.arange(N) + .5) / CELL - .5 + PAD
        sp = ndimage.spline_filter(m, order=3, mode="nearest")
        yy, xx = np.meshgrid(x, x, indexing="ij")
        def at(a, b):
            return ndimage.map_coordinates(sp, [yy + a, xx + b], order=3, prefilter=False, mode="nearest")
        self.h = at(0, 0)
        e = 1 / CELL  # one metre
        px, mx, py, my = at(0, e), at(0, -e), at(-e, 0), at(e, 0)  # rows run south
        self.gx, self.gy = (px - mx) / 2, (py - my) / 2
        hxx, hyy = px + mx - 2 * self.h, py + my - 2 * self.h
        hxy = (at(-e, e) - at(-e, -e) - at(e, e) + at(e, -e)) / 4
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


def measure(co, h):
    out = {}
    for r in LEVELS:
        z = blocks(h, r).astype(np.float64)
        f, to, _ = flood(z)
        d = f - z
        rise, kept = stations(z, f, to, co.cy, co.cx, co.dy, co.dx, co.near, r)
        ok = np.isfinite(rise)
        out[r] = dict(pit_share=float((d > .1).mean()), pit_mm=float(d[d > .1].sum() / d.size * 1000),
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
    with ThreadPoolExecutor(4) as ex:
        return [w for g in ex.map(one, files) for w in g]


def pool(rows, r, key):
    """Quantiles over windows, and the mean over all of them."""
    v = np.array([w["m"][r][key] for w in rows if w["m"][r][key] is not None])
    return [float(np.quantile(v, q)) for q in (.5, .9)] + [float(v.mean())] if v.size else None


def limits(rows):
    """Per slope class and spacing: 90% of the lidar's fit windows lie at or under these."""
    return {c: {r: {k: p[1] for k in KEYS if (p := pool([w for w in rows if w["cls"] == c and w["split"] == "fit"], r, k))}
                for r in LEVELS} for c in range(len(CLASSES))}


def passes(m, lim):
    """True if the window is within the lidar's limits in every number at every spacing (small slack for zeros)."""
    slack = dict(pit_share=.002, pit_mm=.5, pit_max=.1, dam01=.02, dam03=.01, lost=.05)
    return [f"{k}@{r}" for r in LEVELS for k in KEYS
            if m[r][k] is not None and k in lim[r] and m[r][k] > lim[r][k] + slack[k]]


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


def build(names, src, site, work, mean):
    """The generators, unchanged but for their `mod site`, linked to one site.rs whose zero_mean is replaced."""
    work.mkdir(parents=True, exist_ok=True)
    s = site.read_text()
    a = s.index("/// Takes the mean of `f` over the level-18 cell")
    b = s.index("/// The numbers a generator and the lidar are compared by")
    (work / "site.rs").write_text(f"{s[:a]}const MEAN: u32 = {mean};\n{(HERE / 'drainage_mean.rs').read_text()}\n{s[b:]}")
    mods = ""
    for x in names:
        t = (src / f"{x}.rs").read_text()
        t = re.sub(r'(#\[cfg\(not\(feature = "in_crate"\)\)\]\s*)?(#\[path = "site.rs"\]\s*)(#\[cfg[^\n]*\]\s*)?(pub )?mod site;', "", t)
        t = re.sub(r"\b(super|self|crate)::site\b", "site", t)
        (work / f"{x}.rs").write_text(t)
        mods += f'#[path = "{x}.rs"] mod {x};\n'
    mods += "type Form = (&'static str, fn(&Site, [u32; 4]) -> Relief, fn(&Site) -> f32);\n"
    mods += "const FORMS: &[Form] = &[" + ", ".join(f'("{x}", {x}::relief, {x}::weight)' for x in names) + "];\n"
    (work / "main.rs").write_text((HERE / "drainage_forms.rs").read_text().replace("/*FORMS*/", mods))
    rustc = ["rustc", "--edition", "2024", "-O", "-Awarnings", "-Clto=off"]
    subprocess.run(rustc + ["--crate-type", "rlib", "--crate-name", "site", "site.rs", "-o", "libsite.rlib"], cwd=work, check=True)
    subprocess.run(rustc + ["main.rs", "--extern", "site=libsite.rlib", "-o", "drainage_forms"], cwd=work, check=True)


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
    return np.stack([co.h, co.gx, co.gy, co.along, co.across, np.exp(line(area)), co.above, line(cliff), rock, gr], -1)


def lay(k, w, fl, work, threads):
    a, b = work / f"{w['id']}.in", work / f"{w['id']}.{k}.out"
    a.write_bytes(fl.astype("<f4").tobytes())
    subprocess.run([work / "drainage_forms", str(k), a, b, str(w["west"]), str(w["north"]), str(threads)], check=True)
    o = np.fromfile(b, "<f4").reshape(N, N, 2).astype(np.float64)
    return o[..., 0], o[..., 1]


def forms(a, ws, lim, threads):
    """One row per window and set: each generator alone where it belongs, then all by weight."""
    work = pathlib.Path(a.work)
    build(a.names, pathlib.Path(a.src), pathlib.Path(a.site), work, dict(none=0, bump=1, scale=2)[a.mean])

    def run(w):
        co = Coarse(w["m"])
        out, total, wsum = [], 0.0, 0.0
        for ground in ("best", "rule") if len(a.names) > 1 else ("best",):
            fl = fields(co, w, ground)
            for k, x in enumerate(a.names):
                dh, wt = lay(k, w, fl, work, 1)
                if ground == "best" and wt.mean() > .2:
                    out.append((x, wt, dh * np.minimum(wt, 1)))
                if ground == "rule":
                    total, wsum = total + wt * dh, wsum + wt
        if len(a.names) > 1:
            out.append(("ALL", wsum, total / np.maximum(wsum, 1)))
        res = []
        for x, wt, dh in out:
            h = co.h + dh
            m = measure(co, h)
            res.append({k: w[k] for k in ("e", "n", "split", "cls", "slope", "file")} | dict(
                form=x, weight=float(wt.mean()), m=m, bad=passes(m, lim[str(w["cls"])]), rms=float(dh.std()),
                nan=int(np.isnan(dh).sum()), cell_mean=float(np.abs(blocks(dh, CELL)).max())))
        return res
    with ThreadPoolExecutor(threads) as ex:
        return [r for g in ex.map(run, ws) for r in g]


def chosen(per):
    """The windows, kept on the pod's disk after the first reading (that takes minutes, this a second)."""
    c = pathlib.Path(f"/root/l6/bind-drainage/windows{per}.npz")
    if c.exists():
        z = np.load(c, allow_pickle=False)
        return [r | dict(m=m, h=h.astype(np.float64)) for r, m, h in zip(json.loads(str(z["rows"])), z["m"], z["h"])]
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
    ap.add_argument("--per", type=int, default=3, help="windows per file, slope class and split")
    ap.add_argument("--threads", type=int, default=4)
    ap.add_argument("--lidar", default="/root/l6/bind-drainage/lidar.json")
    ap.add_argument("--src", default=str(FORMS_DIR))
    ap.add_argument("--site", default=str(FORMS_DIR / "site.rs"))
    ap.add_argument("--work", default="/root/l6/bind-drainage/work")
    ap.add_argument("--mean", choices=["none", "bump", "scale"], default="bump")
    ap.add_argument("--split", default="test")
    ap.add_argument("--count", type=int, default=4, help="forms: windows per slope class")
    a = ap.parse_args()
    t0 = time.time()
    flood(np.zeros((8, 8)))
    ws = chosen(a.per)
    print(f"{len(ws)} windows read, {time.time() - t0:.0f} s", flush=True)
    if a.what == "forms":
        L = json.load(open(a.lidar))
        ws = [w for c in range(len(CLASSES)) for w in [w for w in ws if w["cls"] == c and w["split"] == a.split][:a.count]]
        real = {(w["e"], w["n"]): w for w in L["rows"]}
        rows = forms(a, ws, L["limits"], a.threads)
        for r in rows:
            r["lidar"] = real[r["e"], r["n"]]["m"]
        json.dump(rows, open(a.out, "w"))
        for x in a.names + ["ALL"]:
            for c, cl in enumerate(CLASSES):
                g = [r for r in rows if r["form"] == x and r["cls"] == c]
                if not g:
                    continue
                print(f"{x:>12} {cl[0]:>2}-{cl[1]:<2} win {len(g)} pass {sum(not r['bad'] for r in g)} rms {np.mean([r['rms'] for r in g]):.2f} "
                      f"cell mean {max(r['cell_mean'] for r in g):.2f} nan {sum(r['nan'] for r in g)}")
                for lv in (4, 1):
                    v = lambda f, k: np.mean([f(r)[k] for r in g if f(r)[k] is not None] or [np.nan])
                    print(f"{'':>18} {lv} m  " + "  ".join(
                        f"{k} {v(lambda r: r['m'][lv], k):.3f} (lidar {v(lambda r: r['lidar'][str(lv)], k):.3f})" for k in KEYS))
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
    for sp in ("fit", "test"):
        for c in range(len(CLASSES)):
            g = [w for w in rows if w["split"] == sp and w["cls"] == c]
            if g:
                bad = [passes(w["m"], lim[c]) for w in g]
                print(sp, CLASSES[c], f"{sum(not b for b in bad)}/{len(g)} windows pass all")
    json.dump(dict(rows=rows, limits=lim), open(a.out, "w"))
    print(f"{time.time() - t0:.0f} s")
