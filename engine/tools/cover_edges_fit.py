"""How strongly each kind of cover follows the relief inside a 32 m block, at 1 m (bind-edges).

The model is the function that ships (landforms/edges.rs): share_k(place) = softmax_k(w_k . x + b_k),
with one offset b_k per block and class, so that the block keeps its shares. Only w is fitted, on one
window, and judged on the other. Input: the 1 m packs of scout-coverpattern (NAIP 2018, lidar heights).
  python cover_edges_fit.py DIR_WITH_PACKS
"""
import os, sys
for k in ("OMP_NUM_THREADS", "OPENBLAS_NUM_THREADS"): os.environ[k] = "2"
import numpy as np
from numba import njit
from scipy import ndimage as N
B = 32
CL = ["rock", "soil", "dry grass", "low green", "brush"]
FT = ["slope", "hollow 3 m", "hollow 10 m", "log2 area", "southness"]
R = np.random.default_rng(49)

@njit
def gather(o, t):
    a = np.ones(len(t), np.float32)
    for k in o:
        if t[k] >= 0: a[t[k]] += a[k]
    return a

def area(d):  # m2 draining through each 1 m cell, steepest fall, inside the window
    h = N.gaussian_filter(d, 1.5); H, W = h.shape; best = np.zeros_like(h); to = np.full(h.shape, -1, "i4")
    idx = np.arange(H * W, dtype="i4").reshape(H, W)
    for dy, dx in [(0, 1), (0, -1), (1, 0), (-1, 0), (1, 1), (1, -1), (-1, 1), (-1, -1)]:
        s = (h - np.roll(h, (-dy, -dx), (0, 1))) / np.hypot(dy, dx); m = s > best
        best[m] = s[m]; to[m] = np.roll(idx, (-dy, -dx), (0, 1))[m]
    return np.log2(gather(np.argsort(-h, axis=None), to.ravel()).reshape(H, W))

CROP = (slice(300, 1836), slice(300, 1836))  # rows, columns of the pack
def load(p):
    z = np.load(p); z = {k: z[k][(..., *CROP)] for k in "cdh"}; c = np.maximum(z["c"] / 20.0, 0); d = z["d"].astype("f4") / 50; ok = (d > 0) & (z["c"] >= 0)
    i = N.distance_transform_edt(~(d > 0), return_distances=False, return_indices=True); d = d[tuple(i)]
    r, g, b, n = z["h"].astype("f4"); nd = (n - r) / (n + r + 1); lum = (r + g + b) / 3
    h, e = np.histogram(nd[::3, ::3], 256); q = h / h.sum(); m = (e[1:] + e[:-1]) / 2; w = np.cumsum(q); mu = np.cumsum(q * m)
    thr = m[np.argmax((mu[-1] * w - mu) ** 2 / (w * (1 - w) + 1e-12))]
    G = lambda s: N.gaussian_filter(d, s)
    gy, gx = np.gradient(G(1.0)); sl = np.hypot(gx, gy); rough = N.gaussian_filter((d - G(3.0)) ** 2, 3.0) ** 0.5
    gy5, gx5 = np.gradient(G(2.0)); asp = -(gy5) / np.sqrt(1 + gx5**2 + gy5**2)  # row runs south: >0 faces south
    x = np.stack([sl / np.sqrt(1 + sl * sl), G(3.0) - G(1.0), G(10.0) - G(3.0), area(d), asp], -1).astype("f4")
    bare = nd < 0.10
    y = np.where(bare, np.where(rough > 0.25, 0, 1), np.where(nd < thr, 2, np.where(N.grey_closing(c, 3) < 1.5, 3, 4)))
    dark = lum < 45
    print(p[-18:], "threshold %.3f dark %.3f" % (thr, dark.mean()), "shares", np.bincount(y[ok & ~dark], minlength=5) / (ok & ~dark).sum())
    return x, y, ok & ~dark

def blocks(x, y, ok, n):
    H, W = y.shape; H, W = H // B, W // B
    f = lambda a: a[:H * B, :W * B].reshape(H, B, W, B, -1).swapaxes(1, 2).reshape(H * W, B * B, -1)
    X, Y, K = f(x), f(y)[..., 0], f(ok)[..., 0]
    s = np.stack([((Y == k) & K).sum(1) for k in range(5)], 1) / np.maximum(K.sum(1), 1)[:, None]
    good = np.flatnonzero((K.mean(1) > 0.85) & (s.max(1) < 0.95)); good = R.permutation(good)[:n]
    return X[good], Y[good], K[good]

def offsets(sc, s, K):  # b so that the mean share over the block is s
    b = np.log(np.maximum(s, 1e-9))
    for _ in range(12):
        e = sc + b[:, None]; e -= e.max(-1, keepdims=True); p = np.exp(e); p /= p.sum(-1, keepdims=True)
        m = (p * K[..., None]).sum(1) / K.sum(1)[:, None]; b += np.log(np.maximum(s, 1e-9)) - np.log(np.maximum(m, 1e-12))
    return p

def fit(X, Y, K, sd, use, it=12):
    x = X[..., use] / sd[use]; I = np.eye(5)[Y] * K[..., None]; s = I.sum(1) / K.sum(1)[:, None]; w = np.zeros((5, len(use)))
    for _ in range(it):
        p = offsets(x @ w.T, s, K); g = np.einsum("bnk,bnf->kf", I - p * K[..., None], x)
        for k in range(5):
            v = p[..., k] * (1 - p[..., k]) * K; xm = (v[..., None] * x).sum(1) / np.maximum(v.sum(1), 1e-9)[:, None]
            c = x - xm[:, None]; A = np.einsum("bn,bnf,bng->fg", v, c, c) + 1e-3 * np.eye(len(use)); w[k] += 0.7 * np.linalg.solve(A, g[k])
        w -= w.mean(0)
    return w

def judge(X, Y, K, sd, use, w, name):
    x = X[..., use] / sd[use]; I = np.eye(5)[Y] * K[..., None]; s = I.sum(1) / K.sum(1)[:, None]; p = offsets(x @ w.T, s, K)
    ll = lambda q: (I * np.log(np.maximum(q, 1e-9))).sum() / K.sum(); l0, l1 = ll(np.broadcast_to(s[:, None], p.shape)), ll(p)
    print("  %-22s deviance explained inside blocks %.3f (coarse only %.3f nats, with relief %.3f)" % (name, 1 - l1 / l0, -l0, -l1))
    return p, s, I

if __name__ == "__main__":
    sys.stdout.reconfigure(line_buffering=True)
    os.chdir(sys.argv[1]); W = {w: load(f"pack_{w}.npz") for w in ("olympus", "redbutte")}
    D = {w: blocks(*W[w], 400) for w in W}
    sd = np.array([0.15, 0.10, 0.50, 2.0, 0.20]); allf = list(range(5))
    print("scales", dict(zip(FT, sd)))
    for w in D: print(w, "spread of x inside blocks", (D[w][0].std(1).mean(0)).round(3))
    for tr, te in (("olympus", "redbutte"), ("redbutte", "olympus")):
        wt = fit(*D[tr], sd, allf); print("fit on", tr); print("   ", " " * 11, FT)
        for k in range(5): print("    %-11s" % CL[k], wt[k].round(2))
        judge(*D[tr], sd, allf, wt, "same window"); judge(*D[te], sd, allf, wt, "other: " + te)
        for f in range(5):
            u = [i for i in allf if i != f]; judge(*D[te], sd, u, fit(*D[tr], sd, u, 6), "without " + FT[f])
    for w in D:
        X, Y, K = D[w]; I = np.eye(5)[Y]; s = (I * K[..., None]).sum(1) / K.sum(1)[:, None]
        for f, ed in ((0, [-9, -.15, -.05, .05, .15, 9]), (1, [-9, -.1, -.03, .03, .1, 9]), (2, [-9, -.5, -.15, .15, .5, 9])):
            q = X[..., f] - X[..., f].mean(1, keepdims=True) if f == 0 else X[..., f]
            print(w, FT[f], ed); [print("    %5.3f of ground" % ((q > a) & (q < c) & K).mean(), ((I - s[:, None])[(q > a) & (q < c) & K]).mean(0).round(3)) for a, c in zip(ed, ed[1:])]
