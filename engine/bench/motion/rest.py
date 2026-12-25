#!/usr/bin/env python3
"""Rest per layer: what changes from frame to frame that the moving camera does not explain (layers.sh writes the clips).
  rest.py OUT_DIR clip [run ...]      -> table, OUT_DIR/<clip>-rest.json
Every second pixel of frame t is moved into frame t-1 with its own depth and both cameras. In 8-bit luma levels:
  rest   mean distance of L_t outside the 3x3 range of frame t-1 around the moved point (0 for a stable surface, however fine:
         resampling cannot leave that range), over all ground pixels whose depth agrees
  geo    share (%) of ground pixels whose depth was not near that point one frame before: parallax edges, and things that appear
  step   40 px tiles whose mean luma (after the move) shifts over 4 levels more than in the frames around: broad one-frame changes
A run without layer X gives X twice: `drop` = share of the picture's rest that disappears with X (what replaces it moves too), and
`own` = rest on X's own pixels (depth differs from the run without X by over 0.2 %) with the share of ground pixels it covers."""
import json, os, sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import numpy as np
BANDS = [("<10m", 0, 10), ("10-30m", 10, 30), ("30-60m", 30, 60), ("60-150m", 60, 150), ("150-400m", 150, 400), ("0.4-1km", 400, 1e3), (">1km", 1e3, 1e8)]
LUM, T = np.array([.2126, .7152, .0722], np.float32), 20


def nb(a, r, f):
    for ax in (0, 1):  # separable
        n = a.shape[ax]; b = a.copy()
        for o in range(-r, r + 1):
            f(b, np.take(a, np.clip(np.arange(n) + o, 0, n - 1), ax), out=b)
        a = b
    return a


class Clip:
    def __init__(s, d, name):
        p = f"{d}/{name}"; s.meta = [json.loads(l) for l in open(p + ".jsonl")]; s.w, s.h = s.meta[0]["size"]; s.n = len(s.meta)
        s.C = np.memmap(p + ".rgb", np.uint8, "r", shape=(s.n, s.h, s.w, 3)); s.D = np.memmap(p + ".depth", np.float32, "r", shape=(s.n, s.h // 2, s.w // 2))
        s.M = [np.array(m["vp_cols"]).reshape(4, 4).T for m in s.meta]; s.cam = [np.array(m["cam"]) for m in s.meta]

    def dist(s, t):
        hh, hw = s.D.shape[1:]; y, x = np.mgrid[0:hh, 0:hw]; z = s.D[t].astype(np.float64)
        P = np.linalg.inv(s.M[t]) @ np.stack([(2 * x + .5) / s.w * 2 - 1, 1 - (2 * y + .5) / s.h * 2, z, np.ones_like(z)]).reshape(4, -1)
        P = P[:3] / np.where(np.abs(P[3]) > 1e-30, P[3], 1e-30); return P, np.where(z.ravel() > 0, np.linalg.norm(P, axis=0), 1e12).reshape(hh, hw)


def rest(s, t):
    """signed excess, depth agrees, ground in view, distance, plain moved difference"""
    w, h = s.w, s.h; hh, hw = s.D.shape[1:]; P, dist = s.dist(t)
    c = s.M[t - 1] @ np.vstack([P + (s.cam[t] - s.cam[t - 1])[:, None], np.ones(P.shape[1])]); cw = np.where(c[3] > 1e-9, c[3], 1e9)
    qx, qy, qz = ((c[0] / cw * .5 + .5) * w).reshape(hh, hw), ((.5 - c[1] / cw * .5) * h).reshape(hh, hw), (c[2] / cw).reshape(hh, hw)
    ok = (dist < 1e8) & (c[3].reshape(hh, hw) > 0) & (qx > 4) & (qx < w - 5) & (qy > 4) & (qy < h - 5)
    D0 = np.array(s.D[t - 1]); ix, iy = np.clip(np.nan_to_num(qx / 2), 0, hw - 1).astype(int), np.clip(np.nan_to_num(qy / 2), 0, hh - 1).astype(int)
    m = ok & (qz >= nb(D0, 3, np.minimum)[iy, ix] * .97) & (qz <= nb(D0, 3, np.maximum)[iy, ix] * 1.03)
    L1 = (s.C[t][::2, ::2].astype(np.float32) @ LUM); L0 = s.C[t - 1].astype(np.float32) @ LUM
    X, Y = np.clip(np.nan_to_num(qx), 0, w - 1).astype(int), np.clip(np.nan_to_num(qy), 0, h - 1).astype(int)
    e = np.minimum(L1 - nb(L0, 1, np.minimum)[Y, X], 0) + np.maximum(L1 - nb(L0, 1, np.maximum)[Y, X], 0)
    return np.where(m, e, 0), m, ok, dist, np.where(m, L1 - L0[Y, X], 0)


def frame(a):
    out, clip, run, t, own_of = a; s = Clip(f"{out}/{clip}-{run}", clip); e, m, ok, dist, d = rest(s, t); r = {}
    def add(k, sel): r[k] = np.array([(sel & ok).sum(), (sel & m).sum(), np.abs(e)[sel & m].sum(), (np.abs(e) > 12)[sel & m].sum()], float)
    add("all", ok)
    for n, a0, a1 in BANDS: add(n, (dist >= a0) & (dist < a1))
    for q in own_of:  # this run's pixels that belong to layer q
        o = Clip(f"{out}/{clip}-{q}", clip); own = np.abs(o.dist(t)[1] / dist - 1) > .002; add("own:" + q, own)
        for n, a0, a1 in BANDS: add(f"own:{q}:{n}", own & (dist >= a0) & (dist < a1))
    hh, hw = e.shape; tile = d[:hh // T * T, :hw // T * T].reshape(hh // T, T, hw // T, T).mean((1, 3))
    return r, tile


def RUNS_OF(out, clip): return sorted(p.name[len(clip) + 1:] for p in Path(out).glob(clip + "-*") if (p / f"{clip}.jsonl").exists())


def main():
    out, clip = sys.argv[1:3]; runs = sys.argv[3:] or RUNS_OF(out, clip); J = {}
    whole = ("full", "repeat", "windy", "new", "gradual"); own_of = [r for r in RUNS_OF(out, clip) if r not in whole]
    with ProcessPoolExecutor(int(os.environ.get("MEASURE_JOBS", 5))) as ex:
        for run in runs:
            n = Clip(f"{out}/{clip}-{run}", clip).n
            R = list(ex.map(frame, [(out, clip, run, t, own_of if run in whole else []) for t in range(1, n)]))
            S = {k: sum(r[0][k] for r in R) for k in R[0][0]}; Z = np.stack([r[1] for r in R]); p = np.pad(Z, ((3, 3), (0, 0), (0, 0)), mode="reflect")
            med = np.median(np.stack([p[3 + o:3 + o + len(Z)] for o in (-3, -2, -1, 1, 2, 3)]), 0); st = np.abs(Z - med) > 4
            J[run] = {"step": int(st.sum()), "step_t": [int(v) for v in st.sum((1, 2))], "k": {k: {"share": v[0] / S["all"][0], "rest": v[2] / max(v[1], 1), "pop": 100 * v[3] / max(v[1], 1), "geo": 100 * (1 - v[1] / max(v[0], 1)), "sum": v[2] / S["all"][1]} for k, v in S.items()}}
            q = Path(f"{out}/{clip}-rest.json"); old = json.loads(q.read_text()) if q.exists() else {}; old.update(J); q.write_text(json.dumps(old)); show(run, J, old)


def show(run, J, old):
    a = J[run]["k"]["all"]; f = old.get("full"); print(f"\n{run}: rest {a['rest']:.3f} pop {a['pop']:.3f}% geo {a['geo']:.2f}% step {J[run]['step']}" + (f"  drop {100 * (1 - a['rest'] / f['k']['all']['rest']):.0f}%" if f and run != "full" else ""))
    for k, v in J[run]["k"].items():
        if k != "all" and v["share"] > .002 and (k.count(":") < 2 or v["sum"] > .02 * a["rest"]): print(f"   {k:24} covers {100 * v['share']:5.1f}%  rest {v['rest']:.3f}  pop {v['pop']:.3f}%  geo {v['geo']:.2f}%  of all rest {100 * v['sum'] / a['rest']:.0f}%")
    sys.stdout.flush()


if __name__ == "__main__": main()
