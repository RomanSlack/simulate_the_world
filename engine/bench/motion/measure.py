#!/usr/bin/env python3
"""Motion-compensated popping, shimmer and settling checks on a STW_MOTION_DUMP (bench/motion/run.sh).
  measure.py PREFIX OUT        PREFIX.luma/.depth/.jsonl (and PREFIX-settled/shot-*.ppm) -> OUT.json, OUT-events.jpg
  measure.py --table DIR [DIR_BEFORE]
Each pixel of frame t (every second one) is moved into frame t-1 with its depth and both cameras:
  shimmer  mean |L_t - L_t-1| after the move, 8-bit luma levels, where the depth agrees
  pop      share (%) of those pixels more than 12 levels outside the 3x3 range of the previous frame
  geo      share (%) whose depth is not in the previous 7x7 neighbourhood: parallax edges, and geometry that
           appears, vanishes or moves; its floor is the real disocclusion of the path
  step     40 px tiles whose mean luma, after the move, shifts over 4 levels more than in the frames around it:
           broad light changes in one frame (cloud shadows, exposure) that stay under the pop threshold
Events are 40 px tiles whose pop or geo in one frame stands far above the same tile a few frames around it.
Settled: the moving frame against the same camera held for 48 frames (luma matched in the median):
  late = mean |difference| of 8x8 block means (missing shadow, tree, terrain), sharp = gradient ratio (1 = as sharp)."""
import json, sys, glob, os
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import numpy as np
BANDS = [(0, 10), (10, 50), (50, 200), (200, 1000), (1000, 1e9)]
NAMES = ["<10m", "10-50m", "50-200m", "0.2-1km", ">1km"]
TILE = 20  # half-resolution pixels


def nb(a, r, f):
    p = np.pad(a, r, mode="edge"); out = a.copy()
    for dy in range(-r, r + 1):
        for dx in range(-r, r + 1):
            f(out, p[r + dy:r + dy + a.shape[0], r + dx:r + dx + a.shape[1]], out=out)
    return out


class Dump:
    def __init__(s, pre):
        s.meta = [json.loads(l) for l in open(pre + ".jsonl") if l.endswith("}\n")]; s.w, s.h = s.meta[0]["size"]; n = min(len(s.meta), os.path.getsize(pre + ".luma") // (s.w * s.h), os.path.getsize(pre + ".depth") // (s.w * s.h)); s.meta = s.meta[:n]
        s.L = np.memmap(pre + ".luma", np.uint8, "r", shape=(n, s.h, s.w))
        s.D = np.memmap(pre + ".depth", np.float32, "r", shape=(n, (s.h + 1) // 2, (s.w + 1) // 2))


def dist_of(D, inv, nx, ny):
    p = inv @ np.stack([nx, ny, D, np.ones_like(D)]).reshape(4, -1)
    return p


def pair(a):
    pre, t = a; s = Dump(pre)
    w, h = s.w, s.h; hh, hw = s.D.shape[1:]
    y, x = np.mgrid[0:hh, 0:hw]; px, py = 2 * x + 0.5, 2 * y + 0.5
    nx, ny = px / w * 2 - 1, 1 - py / h * 2
    M = [np.array(s.meta[k]["vp_cols"]).reshape(4, 4).T for k in (t - 1, t)]
    d1 = s.D[t].astype(np.float64); p = np.linalg.inv(M[1]) @ np.stack([nx, ny, d1, np.ones_like(d1)]).reshape(4, -1)
    wp = np.where(p[3] > 0, p[3], 1e-30); rel = p[:3] / wp; dist = np.linalg.norm(rel, axis=0).reshape(hh, hw)
    rp = rel + (np.array(s.meta[t]["cam"]) - np.array(s.meta[t - 1]["cam"]))[:, None]
    c = M[0] @ np.vstack([rp, np.ones(rp.shape[1])])
    cw = np.where(c[3] > 1e-9, c[3], 1e9)
    qx = ((c[0] / cw * .5 + .5) * w).reshape(hh, hw); qy = ((.5 - c[1] / cw * .5) * h).reshape(hh, hw); qz = (c[2] / cw).reshape(hh, hw)
    ok = (d1 > 0) & (qx > 4) & (qx < w - 5) & (qy > 4) & (qy < h - 5) & (c[3].reshape(hh, hw) > 0)
    D0 = s.D[t - 1]; lo, hi = nb(D0, 3, np.minimum), nb(D0, 3, np.maximum)
    ix, iy = np.clip((qx / 2).astype(int), 0, hw - 1), np.clip((qy / 2).astype(int), 0, hh - 1)
    match = ok & (qz >= lo[iy, ix] * .97) & (qz <= hi[iy, ix] * 1.03)
    L0 = s.L[t - 1].astype(np.float32); L1 = s.L[t][::2, ::2].astype(np.float32)
    fx, fy = np.clip(qx - .5, 0, w - 2), np.clip(qy - .5, 0, h - 2); X, Y = fx.astype(int), fy.astype(int); u, v = fx - X, fy - Y
    B = (L0[Y, X] * (1 - u) + L0[Y, X + 1] * u) * (1 - v) + (L0[Y + 1, X] * (1 - u) + L0[Y + 1, X + 1] * u) * v
    l3, h3 = nb(L0, 1, np.minimum), nb(L0, 1, np.maximum); RX, RY = np.clip(qx.astype(int), 0, w - 1), np.clip(qy.astype(int), 0, h - 1)
    out = np.maximum(np.maximum(l3[RY, RX] - L1, L1 - h3[RY, RX]), 0)
    pop = match & (out > 12); geo = ok & ~match
    r = {"t": t, "n": int(ok.sum())}
    for (a0, a1), nme in zip(BANDS, NAMES):
        b = (dist >= a0) & (dist < a1); m = b & match; k = int((b & ok).sum())
        r[nme] = [k, float(np.abs(L1 - B)[m].sum()), int(pop[m].sum()), int((geo & b).sum()), int(m.sum())]
    th, tw = hh // TILE, hw // TILE
    tile = lambda z: z[:th * TILE, :tw * TILE].reshape(th, TILE, tw, TILE).mean((1, 3))
    with np.errstate(all="ignore"):
        dt = np.where(d1 > 0, dist, 0)
    med = np.median(dt[:th * TILE, :tw * TILE].reshape(th, TILE, tw, TILE).transpose(0, 2, 1, 3).reshape(th, tw, -1), axis=2)
    return r, tile(pop.astype(np.float32)).astype(np.float32), tile(geo.astype(np.float32)).astype(np.float32), med.astype(np.float32), np.abs(tile(np.where(match, L1 - B, 0).astype(np.float32))).astype(np.float32)


def ppm(p):
    from PIL import Image
    a = np.asarray(Image.open(p).convert("RGB")).astype(np.float32)
    return a @ np.array([.2126, .7152, .0722], np.float32)


def settled(pre, s):
    res = []
    for p in sorted(glob.glob(pre + "-settled/shot-*.ppm")):
        f = int(Path(p).stem.split("-")[1]); k = [i for i, m in enumerate(s.meta) if abs(m["path_frame"] - f) <= 1]
        if not k: continue
        A, B = s.L[k[0]].astype(np.float32), ppm(p); g = np.repeat(np.repeat(s.D[k[0]] > 0, 2, 0), 2, 1)[:s.h, :s.w]
        A = A * (np.median(B[g]) / max(np.median(A[g]), 1))
        bl = lambda z: z[:s.h // 8 * 8, :s.w // 8 * 8].reshape(s.h // 8, 8, s.w // 8, 8).mean((1, 3))
        gb = bl(g.astype(np.float32)) > .99; d = np.abs(bl(A) - bl(B))
        gr = lambda z: np.abs(np.diff(z, axis=1))[:, :][g[:, 1:]].mean() + np.abs(np.diff(z, axis=0))[g[1:]].mean()
        res.append({"path_frame": f, "late": round(float(d[gb].mean()), 2), "late_p99": round(float(np.percentile(d[gb], 99)), 1), "sharp": round(float(gr(A) / gr(B)), 3)})
    return res


def main(pre, out):
    s = Dump(pre); n = len(s.meta)
    with ProcessPoolExecutor(int(os.environ.get("MEASURE_JOBS", 8))) as ex:
        R = list(ex.map(pair, [(pre, t) for t in range(3, n)], chunksize=4))
    J = {"frames": n, "bands": {}}
    for nme in NAMES:
        a = np.array([r[0][nme] for r in R], float); k = a[:, 0].sum()
        if k < 1e4: continue
        J["bands"][nme] = {"share": round(k / sum(r[0]["n"] for r in R), 3), "shimmer": round(a[:, 1].sum() / max(a[:, 4].sum(), 1), 3), "pop": round(100 * a[:, 2].sum() / max(a[:, 4].sum(), 1), 3), "geo": round(100 * a[:, 3].sum() / k, 3)}
    for k in ("near_fallback", "fallback", "missing", "near_missing", "stale"):
        v = np.array([m[k] for m in s.meta]); J[k] = {"frames": int((v > 0).sum()), "max": int(v.max())}
    # events: temporal spikes per tile
    P, G, Z, S = (np.stack([r[i] for r in R]) for i in (1, 2, 3, 4)); ev = []
    def excess(V):
        pad = np.pad(V, ((6, 6), (0, 0), (0, 0)), mode="reflect")
        return V - np.sort(np.stack([pad[6 + o:6 + o + len(V)] for o in (-6, -5, -4, -3, -2, 2, 3, 4, 5, 6)]), axis=0)[6]
    E = excess(S) > 4; J["step_tiles"] = int(E.sum()); J["step_frames"] = sorted(([R[t][0]["t"], int(c)] for t, c in enumerate(E.sum((1, 2))) if c >= 12), key=lambda x: -x[1])[:12]
    for name, V in (("pop", P), ("geo", G)):
        E = excess(V); J[name + "_spike_tiles"] = int((E > .15).sum()); J[name + "_spike_frames"] = [[R[t][0]["t"], int(c)] for t, c in enumerate((E > .15).sum((1, 2))) if c >= 6][:60]
        E = E.copy()
        for _ in range(6):
            t, y, x = np.unravel_index(np.argmax(E), E.shape)
            if E[t, y, x] < .1: break
            ev.append({"kind": name, "i": int(R[t][0]["t"]), "path_frame": s.meta[R[t][0]["t"]]["path_frame"], "x": int((x + .5) * TILE * 2), "y": int((y + .5) * TILE * 2), "dist_m": round(float(Z[t, y, x]), 1), "v": round(float(E[t, y, x]), 2)})
            E[max(0, t - 8):t + 9, max(0, y - 4):y + 5, max(0, x - 4):x + 5] = 0
    J["events"] = ev; J["settled"] = settled(pre, s)
    Path(out + ".json").write_text(json.dumps(J, indent=1))
    sheet(s, ev, out)


def sheet(s, ev, out):
    """Rows: events; columns: frames t-2 .. t+2 of the tile (300 x 200 px, luma)."""
    from PIL import Image, ImageDraw
    if not ev: return
    im = Image.new("L", (5 * 301, len(ev) * 216)); dr = ImageDraw.Draw(im)
    for r, e in enumerate(ev):
        x0, y0 = min(max(e["x"] - 150, 0), s.w - 300), min(max(e["y"] - 100, 0), s.h - 200)
        for c, t in enumerate(range(e["i"] - 2, min(e["i"] + 3, len(s.meta)))):
            im.paste(Image.fromarray(np.array(s.L[t, y0:y0 + 200, x0:x0 + 300])), (c * 301, r * 216 + 16))
        dr.text((4, r * 216 + 2), f"{e['kind']} {e['v']}  frame {e['path_frame']} (column 3)  at {e['x']},{e['y']}  {e['dist_m']} m", fill=255)
    im.save(out + "-events.jpg", quality=85)


def table(d, b=None):
    print("clip      band     share  shimmer    pop%    geo%")
    for p in sorted(Path(d).glob("*.json")):
        J = json.loads(p.read_text()); q = Path(b) / p.name if b else None; K = json.loads(q.read_text()) if q and q.exists() else None
        for n, v in J["bands"].items():
            o = K["bands"].get(n) if K else None
            print(f"{p.stem:9} {n:8} {v['share']:5.2f}  " + "  ".join(f"{v[k]:7.3f}" + (f" ({o[k]:.3f})" if o else "") for k in ("shimmer", "pop", "geo")))
        c = lambda J: " ".join(f"{k} {J[k]['frames']}f/{J[k]['max']}" for k in ("near_fallback", "fallback", "missing", "near_missing", "stale")) + f" | spikes pop {J['pop_spike_tiles']} geo {J['geo_spike_tiles']} step {J.get('step_tiles')} {J.get('step_frames', [])[:4]} | settled " + " ".join(f"{x['path_frame']}:{x['late']}/{x['late_p99']}/{x['sharp']}" for x in J["settled"])
        print("   ", c(J));
        if K: print("  was", c(K))


if sys.argv[1] == "--table": table(*sys.argv[2:4])
else: main(sys.argv[1], sys.argv[2])
