"""Judges gully generators against the lidar on the same windows (cut by swarm/form-gullies' landform_gullies.py).

    gullies_b2_judge.py random N              N more windows, seeded draw, median slope over 0.4: prints E,N
    gullies_b2_judge.py DIR NAME [NAME ..]    DIR/<e>_<n>.f32 against DIR/NAME/<e>_<n>.f32, sheet DIR/judge.jpg

Every number is taken on `height - coarse` with the same coarse surface for all. Joined: a gully is a line of
steepest descent with 60 m2 or more above it that lies 0.12 m or more below its surroundings (Gaussian of 6 m).
Followed down, it joins another gully or a stream (1 ha above it), leaves the window (not counted), or ends: 10 m on without a bed, or a pit.
"""
import glob
import json
import multiprocessing
import os
import sys

import numba
import numpy as np
import scipy.ndimage as nd

import landform_gullies as lg


@numba.njit(cache=True)
def walk(to, order, gully, trunk):
    n = to.size
    fed = np.zeros(n, np.bool_)
    for c in range(n):
        if gully[c] and to[c] >= 0:
            fed[to[c]] = True
    own = np.full(n, -1, np.int64)
    joins = ends = out = pits = 0
    m = int(np.sqrt(n))
    length = []
    for c in order:
        if not gully[c] or fed[c] or own[c] >= 0:
            continue
        p, gap, cells, how = c, 0, 0, 0
        while True:
            if own[p] >= 0 or trunk[p]:
                how = 1
                break
            y, x = p // m, p % m
            if y < 3 or x < 3 or y >= m - 3 or x >= m - 3:
                how = 2
                break
            own[p] = c
            if gully[p]:
                cells += 1
                gap = 0
            else:
                gap += 1
            if gap >= 10 or to[p] < 0:
                pits += to[p] < 0
                break
            p = to[p]
        if cells < 12:
            continue
        length.append(cells)
        if how == 1:
            joins += 1
        elif how == 2:
            out += 1
        else:
            ends += 1
    return joins, ends, out, pits, np.array(length)


def one(job):
    f, names = job
    e, n = map(int, os.path.basename(f)[:-4].split("_"))
    co, gx, gy, _, _, la, w = np.fromfile(f, np.float32).reshape(7, lg.N, lg.N)
    res, ims = {}, []
    for k in ["lidar"] + names:
        h = w if k == "lidar" else co + np.fromfile(f"{os.path.dirname(f)}/{k}/{os.path.basename(f)}", np.float32).reshape(lg.N, lg.N)
        keep = f[:-4] + ".judge3.json"
        ims.append(lg.shade(h))
        if k == "lidar" and os.path.exists(keep):
            res[k] = json.load(open(keep))
            continue
        d = lg.numbers(h, co, gx, gy)
        to, order = lg.d8(h, 1.0)
        a = lg.accumulate(to.ravel(), order)
        r = h - co
        inc = nd.gaussian_filter(r, 6) - nd.gaussian_filter(r, 1)
        j, x, o, pi, le = walk(to.ravel(), order, (a >= 60) & (inc.ravel() > .12), a >= 1e4)
        d |= dict(joins=j, ends=x, out=o, inpit=pi, length=round(float(np.mean(le)), 1) if len(le) else float("nan"),
                  run=round(float(2 ** np.median(la) / 32), 1))
        res[k] = d
        if k == "lidar":
            json.dump(d, open(keep, "w"))
    return e, n, res, ims


def judge(out, names):
    warm = np.random.rand(16, 16)
    to, order = lg.d8(warm, 1.0)
    lg.junctions(to.ravel(), lg.accumulate(to.ravel(), order), 16, 60, 8), lg.fill(warm)
    walk(to.ravel(), order, np.ones(256, np.bool_), np.zeros(256, np.bool_))
    with multiprocessing.Pool(2) as pool:
        rs = pool.map(one, [(f, names) for f in sorted(glob.glob(out + "/*_*.f32"))])
    al = {k: [r[2][k] for r in rs] for k in ["lidar"] + names}
    print(len(rs), "windows; mean over windows, then mean distance from the lidar window by window")
    for q in ("band", "oct", "slopes", "aniso", "gap", "depth", "per100", "V", "skew", "junction", "channel", "flow8", "pits", "up", "length"):
        t = {k: np.array([np.full(3, np.nan) if d[q] is None else np.array(d[q], float) for d in v]) for k, v in al.items()}
        with np.errstate(all="ignore"):
            print(f"{q:9}", "  ".join(f"{k} {np.round(np.nanmean(v, 0), 3).tolist()}" + ("" if k == "lidar" else f" off {np.nanmean(np.abs(v - t['lidar'])):.3f}") for k, v in t.items()))
    for k, v in al.items():
        j, x, o = (sum(d[q] for d in v) for q in ("joins", "ends", "out"))
        gap, run = np.array([d["gap"] for d in v]), np.array([d["run"] for d in v])
        ok = np.isfinite(gap)
        rank = lambda a: np.argsort(np.argsort(a))
        fit = np.polyfit(np.log(run[ok]), np.log(gap[ok]), 1)[0] if ok.sum() > 2 and np.ptp(run[ok]) else float("nan")
        lid = np.array([d["gap"] for d in al["lidar"]])
        both = ok & np.isfinite(lid)
        print(f"{k:9} joined {j / max(j + x, 1):.3f} of {j + x} ({o} leave, {sum(d['inpit'] for d in v)} pits)   spacing ~ run^{fit:.2f}, rank correlation {np.corrcoef(rank(run[ok]), rank(gap[ok]))[0, 1]:.2f}; spacing off {np.median(np.abs(np.log2(gap[both] / lid[both]))):.2f} octaves")
    pick = rs[::max(1, len(rs) // 9)][:9]
    lg.sheet([i for r in pick for i in r[3]], len(names) + 1, out + "/judge.jpg")
    print("sheet rows:", [r[:2] for r in pick], "columns: lidar", names)


def random(count):
    rng = np.random.default_rng(45)
    hs = [lg.load(f) for f in lg.tile_files()[1:]]
    while count:
        h, dx, e0, n0 = hs[rng.integers(len(hs))]
        y, x = rng.integers(8, min(h.shape) // 32 - 14, 2) * 32
        w = h[y:y + 384, x:x + 384]
        if np.isfinite(w).all() and np.median(np.hypot(*np.gradient(nd.zoom(w, 1 / 32, order=1), 32.0))) > .4:
            print(f"{int(e0 + x + 192)},{int(n0 - y - 192)}", end=" ")
            count -= 1


if __name__ == "__main__":
    random(int(sys.argv[2])) if sys.argv[1] == "random" else judge(sys.argv[1], sys.argv[2:])
