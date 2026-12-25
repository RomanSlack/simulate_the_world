"""End-to-end landform test, step 3: compares the built ground with the hidden 1 m lidar.

    python score.py DATA_DIR A|B [LABEL]

Fixed before the first result:
- "Factor off" = exp(mean |ln(built / lidar)|) over RMS slope and RMS curvature, along and across the fall, at
  lags of 2, 4, 8, 16 and 32 cells of level 23 (2.2 to 35 m): 20 numbers. 1.0 is perfect, 2 means twice too
  rough or too smooth. The fall is that of the lidar's smooth surface, the same for every candidate.
- Slope at a lag is taken after each surface's own smooth surface (Catmull-Rom through its level-18 means) is
  taken off, so the tilt does not count. Curvature (second difference) is taken on the full height.
- A window is won by the smaller factor. Noise against landforms is the question; coarse alone is the floor.
"""
import hashlib
import heapq
import json
import sys
from pathlib import Path

import numpy as np
from scipy import ndimage

D, START = Path(sys.argv[1]), sys.argv[2]
META = json.load(open(D / "windows.json"))
W, P, N = META["w18"], META["pad18"], (META["w18"] + 2 * META["pad18"]) * 32
NAMES = ["coarse", "noise", "landforms", "forms only"]
LAGS = [2, 4, 8, 16, 32]
IN = slice(P * 32, (P + W) * 32)


def means(h): return h.reshape(h.shape[0] // 32, 32, -1, 32).mean((1, 3))


def smooth(h):
    """Catmull-Rom through the level-18 means; right in the window, held at the rim."""
    c = np.pad(means(h), 2, mode="edge")
    x = (np.arange(N) + .5) / 32 + 1.5
    i, t = x.astype(int), x % 1
    w = .5 * np.array([-t**3 + 2 * t * t - t, 3 * t**3 - 5 * t * t + 2, -3 * t**3 + 4 * t * t + t, t**3 - t * t])
    r = sum(w[k][:, None] * c[i - 1 + k] for k in range(4))
    return sum(w[k] * r[:, i - 1 + k] for k in range(4))


def octaves(a):
    out = []
    while a.shape[0] >= 32:
        b = a.reshape(a.shape[0] // 2, 2, -1, 2).mean((1, 3))
        out.append(np.sqrt(np.mean((a - b.repeat(2, 0).repeat(2, 1)) ** 2)))
        a = b
    return out


def grad(z, m):
    g = np.gradient(z)
    q = np.linalg.inv(np.array(m) / 32)
    return q[0, 0] * g[1] + q[0, 1] * g[0], q[1, 0] * g[1] + q[1, 1] * g[0]


def spectra(h, r, fall, m):
    """RMS slope (residual) and curvature (full) per lag; rows: slope along, across, curvature along, across."""
    q = np.linalg.inv(np.array(m).T / 32)  # metres (east, north) to cells (i, j)
    unit = float(np.sqrt(abs(np.linalg.det(np.array(m) / 32))))
    jj, ii = np.mgrid[IN, IN][:, ::2, ::2].astype(float)
    ch, cr_ = (ndimage.spline_filter(v.astype(np.float64), 3) for v in (h, r))
    at = lambda c, di, dj: ndimage.map_coordinates(c, [jj + dj, ii + di], order=3, prefilter=False)
    fe, fn = (f[IN, IN][::2, ::2] for f in fall)
    out = np.empty((4, len(LAGS)))
    for a, (e, n) in enumerate([(fe, fn), (-fn, fe)]):
        di, dj = q[0, 0] * e + q[0, 1] * n, q[1, 0] * e + q[1, 1] * n
        for k, lag in enumerate(LAGS):
            s = lag * unit
            out[a, k] = np.sqrt(np.mean((at(cr_, di * s / 2, dj * s / 2) - at(cr_, -di * s / 2, -dj * s / 2)) ** 2)) / s
            out[2 + a, k] = np.sqrt(np.mean((at(ch, di * s, dj * s) + at(ch, -di * s, -dj * s) - 2 * at(ch, 0, 0)) ** 2)) / s ** 2
    return out


def pits(h):
    """Share of the ground that lies in closed pits deeper than 0.1 m (priority flood, level-22 cells)."""
    z = h.reshape(h.shape[0] // 2, 2, -1, 2).mean((1, 3))
    n = z.shape[0]
    f = np.full((n, n), np.inf)
    q = []
    for c in range(n):
        for y, x in ((0, c), (n - 1, c), (c, 0), (c, n - 1)):
            if f[y, x] == np.inf:
                f[y, x] = z[y, x]
                q.append((z[y, x], y, x))
    heapq.heapify(q)
    while q:
        v, y, x = heapq.heappop(q)
        for b, a in ((y - 1, x), (y + 1, x), (y, x - 1), (y, x + 1), (y - 1, x - 1), (y - 1, x + 1), (y + 1, x - 1), (y + 1, x + 1)):
            if 0 <= b < n and 0 <= a < n and f[b, a] == np.inf:
                f[b, a] = max(v, z[b, a])
                heapq.heappush(q, (f[b, a], b, a))
    return float(((f - z) > .1).mean())


def degrees(h, m):
    e, n = grad(h, m)
    return np.degrees(np.arctan(np.hypot(e, n)))[IN, IN]


def main():
    k = len(META["windows"])
    truth = np.fromfile(D / "truth.f32", "<f4").reshape(k, N, N).astype(np.float64)
    built = np.fromfile(D / f"out{START}.f32", "<f4")
    built = built[:built.size // (4 * N * N) * 4 * N * N].reshape(-1, 4, N, N).astype(np.float64)
    if len(built) < k:
        print(f"ONLY {len(built)} OF {k} WINDOWS FINISHED")
        k = len(built)
    rows, trees = [], []
    for w in range(k):
        meta, m = META["windows"][w], META["windows"][w]["metric"]
        # one file per finished window, named by what was scored, so a rerun reads it instead of scoring again
        kept = D / f"score{START}-{w}-{hashlib.sha256(built[w].tobytes()).hexdigest()[:12]}.json"
        if kept.exists():
            c = json.load(open(kept))
            rows.append(c["row"])
            trees.append((np.array(c["err"]), np.array(c["wood"]), np.array(c["raw"])))
            continue
        off = np.median(means(truth[w]) - means(built[w, 0]))  # datum and offset, one number per window
        sm = smooth(truth[w])
        e, n = grad(ndimage.gaussian_filter(sm, 16), m)
        s = np.maximum(np.hypot(e, n), 1e-9)
        fall = (-e / s, -n / s)
        res = {}
        for name, h in [("lidar", truth[w])] + list(zip(NAMES, built[w])):
            r = h - smooth(h)
            res[name] = dict(sp=spectra(h, r, fall, m), oc=np.array(octaves(r[IN, IN])), dg=np.quantile(degrees(h, m), [.1, .25, .5, .75, .9, .99]), pit=pits(h[IN, IN]))
        t = res["lidar"]
        row = dict(w=w, zone=meta["zone"], e=meta["e"], n=meta["n"], elev=meta["elev"], slope=meta["slope"], forest=meta["forest"], built=meta["built"])
        for name in NAMES:
            v = res[name]
            l = np.log(v["sp"] / t["sp"])
            row[name] = dict(factor=float(np.exp(np.abs(l).mean())), bias=float(np.exp(l.mean())),
                             slope=float(np.exp(np.abs(l[:2]).mean())), curv=float(np.exp(np.abs(l[2:]).mean())),
                             along=np.exp(l[[0, 2]].mean(0)).round(2).tolist(), across=np.exp(l[[1, 3]].mean(0)).round(2).tolist(),
                             aniso=float(np.exp((l[1] - l[0] + l[3] - l[2]).mean() / 2)),
                             oct=float(np.exp(np.abs(np.log(v["oc"][:5] / t["oc"][:5])).mean())), octaves=v["oc"].round(4).tolist(),
                             deg=float(np.abs(v["dg"] - t["dg"]).mean()), quant=v["dg"].round(1).tolist(), pit=v["pit"])
        row["lidar"] = dict(octaves=t["oc"].round(4).tolist(), quant=t["dg"].round(1).tolist(), pit=t["pit"], spectra=t["sp"].round(5).tolist())
        rows.append(row)
        d = (means(built[w, 0]) - means(truth[w]) + off)[P:P + W, P:P + W]
        trees.append((d, np.fromfile(D / f"forest{w}.u1", "u1").reshape(W, W).astype(bool), means(built[w, 0])[P:P + W, P:P + W] - means(truth[w])[P:P + W, P:P + W]))
        json.dump(dict(row=row, err=trees[-1][0].tolist(), wood=trees[-1][1].tolist(), raw=trees[-1][2].tolist()), open(kept, "w"))
    json.dump(rows, open(D / f"score{START}.json", "w"), indent=1)

    print(f"\nSTART {START}  factor off, 1.0 = like the lidar (slope and curvature, along and across the fall, 2 to 35 m)")
    print(" w zone       E   N   elev slope wood built | coarse noise  forms only | bias noise forms | degrees off c/n/f | pits % lidar n f")
    for r in rows:
        c, n, f, o = (r[x] for x in NAMES)
        print(f"{r['w']:2d} {r['zone']:9s} {r['e']} {r['n']} {r['elev']:6.0f} {r['slope']:4.1f}  {r['forest']:.2f} {r['built']:.2f} | {c['factor']:6.2f} {n['factor']:5.2f} {f['factor']:6.2f} {o['factor']:5.2f}{' *' if f['factor'] < n['factor'] else '  '}| {n['bias']:5.2f} {f['bias']:5.2f} | {c['deg']:4.1f} {n['deg']:4.1f} {f['deg']:4.1f} | {100 * r['lidar']['pit']:4.1f} {100 * n['pit']:4.1f} {100 * f['pit']:4.1f}")
    rng = np.random.default_rng(1)
    gm = lambda rs, x, q="factor": float(np.exp(np.mean([np.log(r[x][q]) for r in rs])))
    for z in ("front", "foothills", "high", "all"):
        rs = [r for r in rows if z in (r["zone"], "all")]
        print(f"{z:9s} n={len(rs):2d} factor " + "  ".join(f"{x} {gm(rs, x):.2f}" for x in NAMES) + f" | slope n/f {gm(rs, 'noise', 'slope'):.2f}/{gm(rs, 'landforms', 'slope'):.2f} curv {gm(rs, 'noise', 'curv'):.2f}/{gm(rs, 'landforms', 'curv'):.2f} octaves {gm(rs, 'noise', 'oct'):.2f}/{gm(rs, 'landforms', 'oct'):.2f} across:along {gm(rs, 'noise', 'aniso'):.2f}/{gm(rs, 'landforms', 'aniso'):.2f} | landforms win {sum(r['landforms']['factor'] < r['noise']['factor'] for r in rs)} of {len(rs)}")
    d = np.array([np.log(r["noise"]["factor"] / r["landforms"]["factor"]) for r in rows])
    b = np.exp(np.quantile(d[rng.integers(0, k, (10000, k))].mean(1), [.025, .975]))
    print(f"noise factor / landforms factor: {np.exp(d.mean()):.3f}, 95% over windows {b[0]:.3f} to {b[1]:.3f} (above 1: landforms better)")
    for x in ("noise", "landforms"):
        for q in ("along", "across"):
            print(f"  {x:9s} {q:6s} built / lidar at 2, 4, 9, 18, 35 m: " + " ".join(f"{v:.2f}" for v in np.exp(np.mean([np.log(r[x][q]) for r in rows], 0))))
    err, wood = np.concatenate([t[0].ravel() for t in trees]), np.concatenate([t[1].ravel() for t in trees])
    raw = np.concatenate([t[2].ravel() for t in trees])
    ms = lambda v: float(np.sqrt(np.mean(v ** 2)))
    print(f"34 m means against lidar (window median taken out): RMS {ms(err):.2f} m; wood ({wood.mean():.0%} of cells) {ms(err[wood]) if wood.any() else 0:.2f}, open {ms(err[~wood]):.2f} m; median height over lidar: wood {np.median(raw[wood]) if wood.any() else 0:.2f}, open {np.median(raw[~wood]):.2f} m")


main()
