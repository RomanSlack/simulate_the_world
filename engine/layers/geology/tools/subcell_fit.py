"""geology-0006: fit P(bare | terrain shape) on the 2013 lidar's 1 m labels and validate on held-out tiles.

Input: chm1m/<tile>.npz from subcell_labels.py (label: can <= 0.5 m bare, else not bare, on columns with
points; features from the 1 m feature DTM). Features per 1 m pixel, all from the DTM:
  slope (deg), slope of the 7 m-smoothed surface, sin and cos of the downslope azimuth,
  TPI at 7, 15, 30 m (height minus the mean of the (2r+1)^2 box), curvature at 7, 15, 30 m
  (Laplacian of the Gaussian-smoothed surface, sigma r / 2, in 1/m x 100).
Model: logistic regression on a piecewise-linear basis of each feature (knots at deciles) plus
slope x TPI interactions, fitted by Newton / IRLS with a small ridge, on a sample of training pixels.
Split: spatial, by 2 km bands of tile rows (held out: (ty // 2) % 3 == 0) unless --test is given.

Validation on held-out tiles, against rock1's score q = slope + 0.5 convexity (build_rock.py, CURV_M
2.4 m, here 2 m on the 1 m grid):
  - pixel AUC of P and q for bare;
  - calibration: P deciles against the observed bare share;
  - within-cell placement at 2.4 m sub-cells over 38.4 m (16 x 16) blocks: each block's measured
    bare share n / 256 is placed on its n highest-scoring sub-cells (as the masks do); IoU with the
    measured bare sub-cells for P, q and random (the cell mean is exact by construction);
  - band-pass contrast (difference of Gaussians, sigma 1, 2, 4, 8 sub-cells, std) of the placed
    masks against the measured one;
  - between-cell: the std of the 38.4 m block bare share (measured), for the coarse-band question.
Writes model.npz (basis knots, weights) beside the tiles, and prints the report.
Usage: subcell_fit.py [--test TX_TY,...] [--sample N]"""
import sys, os, glob, argparse, json
import numpy as np
from scipy.ndimage import uniform_filter, gaussian_filter, laplace

D = os.environ.get("STW_CHM1M", "/workspace/stw/derived/geology/lidar_canopy/v2/chm1m")
M = 40
NAMES = ["slope", "slope7", "asp_sin", "asp_cos", "tpi7", "tpi15", "tpi30", "curv7", "curv15", "curv30"]
# STW_SUBCELL_ROUGH=1 adds the DTM's 1 m roughness (std over 5 x 5 m of the height minus its 1.5 m Gaussian):
# outcrops are rough in a bare-earth DTM, interpolated ground under canopy is smooth
ROUGH = os.environ.get("STW_SUBCELL_ROUGH", "0") == "1"
if ROUGH:
    NAMES.append("rough5")


def features(dtm):
    z = np.where(np.isfinite(dtm), dtm, np.nanmean(dtm)).astype(np.float64)
    gy, gx = np.gradient(z)  # rows run north to south: d/drow = -d/dnorth
    slope = np.degrees(np.arctan(np.hypot(gx, gy)))
    z7 = gaussian_filter(z, 3.5)
    g7y, g7x = np.gradient(z7)
    slope7 = np.degrees(np.arctan(np.hypot(g7x, g7y)))
    # downslope azimuth (clockwise from north): downhill east = -gx, downhill north = +gy
    az = np.arctan2(-g7x, g7y)
    F = [slope, slope7, np.sin(az), np.cos(az)]
    for r in (7, 15, 30):
        F.append(z - uniform_filter(z, 2 * r + 1))
    for r in (7, 15, 30):
        F.append(-100.0 * laplace(gaussian_filter(z, r / 2.0)))  # positive on ribs
    if ROUGH:
        d = z - gaussian_filter(z, 1.5)
        F.append(np.sqrt(np.maximum(uniform_filter(d * d, 5) - uniform_filter(d, 5) ** 2, 0)))
    # rock1's q: slope + 0.5 atan((h - mean of 4 at +-2 m) / 2 m), degrees
    nb = 0.25 * (np.roll(z, 2, 0) + np.roll(z, -2, 0) + np.roll(z, 2, 1) + np.roll(z, -2, 1))
    q = slope + 0.5 * np.degrees(np.arctan((z - nb) / 2.0))
    return np.stack(F, -1).astype(np.float32), q.astype(np.float32), np.isfinite(dtm) & np.isfinite(uniform_filter(dtm, 61))


def load(tile):
    try:
        z = np.load(f"{D}/{tile}.npz")
        z["have"]
    except Exception:  # still being written
        return None
    if "empty" in z:
        return None
    F, q, okd = features(z["dtm"])
    s = (slice(M, M + 1000), slice(M, M + 1000))
    can, have = z["can"].astype(np.float32)[s], z["have"][s]
    y = can <= 0.5
    # offset: logit of the measured bare share over the surrounding 39 m (about one field cell), so
    # the fit learns placement inside a cell, not the cell's level (f sets that, rule 4)
    hv = uniform_filter(have.astype(np.float64), 39)
    sh = np.clip(uniform_filter((y & have).astype(np.float64), 39) / np.maximum(hv, 1e-6), 0.02, 0.98)
    off = np.log(sh / (1 - sh)).astype(np.float32)
    return dict(F=F[s], q=q[s], ok=have & okd[s] & (hv > 0.5) & domain(tile), y=y, can=can, off=off)


_DIAG = None


def domain(tile):
    """Pixels whose nearest level-18 field cell is rock-bearing bedrock (f > 0, lithology >= 2)."""
    global _DIAG
    from scipy.spatial import cKDTree
    from pyproj import Transformer
    if _DIAG is None:
        z = np.load(os.environ.get("STW_ROCK_DIAG", "/workspace/stw/derived/geology/rock/v20/diag.npz"))
        lat, lon, f, li = z["lat"], z["lon"], z["f"], z["lith"]
        m = (lat > 40.4) & (lat < 40.8) & (lon > -111.95) & (lon < -111.6)
        E, N = Transformer.from_crs(4326, 26912, always_xy=True).transform(lon[m], lat[m])
        _DIAG = (np.stack([E, N], 1), ((f[m] > 0) & (li[m] >= 2)))
    xy, rock = _DIAG
    tx, ty = map(int, tile.split("_"))
    gx, gy = np.meshgrid(tx * 1000 + 0.5 + np.arange(1000), ty * 1000 + 999.5 - np.arange(1000))
    sel = (xy[:, 0] > tx * 1000 - 60) & (xy[:, 0] < tx * 1000 + 1060) & (xy[:, 1] > ty * 1000 - 60) & (xy[:, 1] < ty * 1000 + 1060)
    if not sel.any():
        return np.zeros((1000, 1000), bool)
    d, k = cKDTree(xy[sel]).query(np.stack([gx.ravel(), gy.ravel()], 1))
    return (rock[sel][k] & (d < 30)).reshape(1000, 1000)


def basis(F, knots):
    cols = [np.ones(len(F), np.float32)]
    for k in range(F.shape[1]):
        x = F[:, k]
        cols.append(x)
        for t in knots[k]:
            cols.append(np.maximum(x - t, 0))
    s, t7, t30 = F[:, 0], F[:, 4], F[:, 6]
    cols += [s * t7 / 50.0, s * t30 / 50.0, F[:, 1] * F[:, 8] / 50.0]
    return np.stack(cols, 1).astype(np.float64)


def fit(X, y, off, ridge=1e-3, iters=25):
    mu, sd = X.mean(0), X.std(0)
    sd[0], mu[0] = 1.0, 0.0
    sd[sd == 0] = 1.0
    Z = (X - mu) / sd
    w = np.zeros(Z.shape[1])
    for it in range(iters):
        p = 1 / (1 + np.exp(-np.clip(Z @ w + off, -30, 30)))
        g = Z.T @ (p - y) + ridge * len(y) * w
        H = (Z * (p * (1 - p))[:, None]).T @ Z + ridge * len(y) * np.eye(len(w))
        step = np.linalg.solve(H, g)
        w -= step
        if np.abs(step).max() < 1e-6:
            break
    return w / sd, -(mu / sd) @ w  # weights on raw X, plus intercept shift


def predict(X, w, b):
    return 1 / (1 + np.exp(-np.clip(X @ w + b, -30, 30)))


def auc(s, y):
    o = np.argsort(s, kind="stable")
    r = np.empty(len(s)); r[o] = np.arange(1, len(s) + 1)
    n1 = y.sum(); n0 = len(y) - n1
    return (r[y].sum() - n1 * (n1 + 1) / 2) / max(n1 * n0, 1)


def sub24(a):  # 1 m -> 2.4 m sub-cells over 38.4 m blocks: 1000 m holds 26 blocks of 38.4 m (998.4 m)
    n = 26 * 16
    idx = (np.arange(n) * 2.4).astype(int)
    out = np.zeros((n, n))
    w = np.zeros((n, n))
    for dj in range(3):
        for di in range(3):
            jj = np.minimum(idx + dj, 999); ii = np.minimum(idx + di, 999)
            wt = np.clip(np.minimum(idx + dj + 1, (np.arange(n) + 1) * 2.4) - np.maximum(idx + dj, np.arange(n) * 2.4), 0, 1)[:, None] * \
                 np.clip(np.minimum(idx + di + 1, (np.arange(n) + 1) * 2.4) - np.maximum(idx + di, np.arange(n) * 2.4), 0, 1)[None, :]
            out += wt * a[np.ix_(jj, ii)]
            w += wt
    return out / np.maximum(w, 1e-9)


def place(score, n):
    """Per 16 x 16 block, the n highest-scoring sub-cells -> 1."""
    B = score.reshape(26, 16, 26, 16).transpose(0, 2, 1, 3).reshape(26, 26, 256)
    o = np.argsort(-B, -1)
    rank = np.empty_like(o); np.put_along_axis(rank, o, np.arange(256)[None, None, :].repeat(26, 0).repeat(26, 1), -1)
    m = (rank < n[..., None]).astype(np.float64)
    return m.reshape(26, 26, 16, 16).transpose(0, 2, 1, 3).reshape(416, 416)


def bands(m, valid):
    out = []
    for s in (1, 2, 4, 8):
        d = gaussian_filter(m, s * 0.5) - gaussian_filter(m, s)
        out.append(d[valid].std())
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--test", default="")
    ap.add_argument("--sample", type=int, default=3_000_000)
    a = ap.parse_args()
    tiles = sorted(os.path.basename(p)[:-4] for p in glob.glob(f"{D}/*_*.npz"))
    test = set(a.test.split(",")) if a.test else {t for t in tiles if (int(t.split("_")[1]) // 2) % 3 == 0}
    rng = np.random.default_rng(20261212)
    data = {}
    for t in tiles:
        d = load(t)
        if d is not None and d["ok"].mean() > 0.05:
            data[t] = d
    train = [t for t in data if t not in test]
    test = [t for t in data if t in test]
    print(f"tiles: train {len(train)}, test {len(test)} ({','.join(test)})", flush=True)
    Ftr = np.concatenate([data[t]["F"][data[t]["ok"]] for t in train])
    ytr = np.concatenate([data[t]["y"][data[t]["ok"]] for t in train])
    otr = np.concatenate([data[t]["off"][data[t]["ok"]] for t in train])
    pick = rng.choice(len(ytr), min(a.sample, len(ytr)), replace=False)
    Ftr, ytr, otr = Ftr[pick], ytr[pick].astype(np.float64), otr[pick].astype(np.float64)
    knots = [np.quantile(Ftr[:, k], np.linspace(0.1, 0.9, 9)) for k in range(Ftr.shape[1])]
    w, b = fit(basis(Ftr, knots), ytr, otr)
    print(f"train pixels {len(ytr)}, bare share {ytr.mean():.3f}", flush=True)
    np.savez(os.environ.get("STW_SUBCELL_MODEL", f"{D}/model.npz"), knots=np.array(knots), w=w, b=b, names=np.array(NAMES), test=np.array(test))

    P_all, Y_all, Q_all, S_all, C_all = [], [], [], [], []
    iou = {"P": [], "q": [], "random": []}
    bnd = {"measured": [], "P": [], "q": []}
    cell_sd = []
    for t in test:
        d = data[t]
        Fl = d["F"].reshape(-1, len(NAMES))
        P = predict(basis(Fl, knots), w, b).reshape(1000, 1000)
        ok, y = d["ok"], d["y"]
        P_all.append(P[ok]); Y_all.append(y[ok]); Q_all.append(d["q"][ok]); S_all.append(d["F"][..., 0][ok])
        C_all.append(1 / (1 + np.exp(-(np.log(P[ok] / (1 - P[ok])) + d["off"][ok]))))
        # 2.4 m sub-cells
        cov = sub24(ok.astype(float))
        yb = sub24(np.where(ok, y, 0).astype(float)) / np.maximum(cov, 1e-9)
        valid = (cov > 0.6) & (sub24(ok.astype(float)) > 0.6)
        Pb, qb = sub24(P), sub24(d["q"])
        truth = (yb > 0.5).astype(float)
        Bv = valid.reshape(26, 16, 26, 16).transpose(0, 2, 1, 3).reshape(26, 26, 256).all(-1)
        n = truth.reshape(26, 16, 26, 16).transpose(0, 2, 1, 3).reshape(26, 26, 256).sum(-1).astype(int)
        mixed = Bv & (n > 0) & (n < 256)
        for name, sc in (("P", Pb), ("q", qb), ("random", rng.random(Pb.shape))):
            m = place(sc, n)
            T = truth.reshape(26, 16, 26, 16).transpose(0, 2, 1, 3).reshape(26, 26, 256)[mixed]
            Mm = m.reshape(26, 16, 26, 16).transpose(0, 2, 1, 3).reshape(26, 26, 256)[mixed]
            iou[name].append(((T * Mm).sum(), (np.maximum(T, Mm)).sum()))
            if name != "random":
                vb = np.kron(Bv, np.ones((16, 16))).astype(bool)
                bnd[name].append(bands(m, vb))
        vb = np.kron(Bv, np.ones((16, 16))).astype(bool)
        bnd["measured"].append(bands(truth, vb))
        cell_sd.append(n[Bv] / 256.0)
    P_all, Y_all, Q_all, S_all, C_all = map(np.concatenate, (P_all, Y_all, Q_all, S_all, C_all))
    print(f"held-out pixels {len(Y_all)}, bare share {Y_all.mean():.3f}")
    print(f"pixel AUC: P {auc(P_all, Y_all):.3f}  q {auc(Q_all, Y_all):.3f}  slope {auc(S_all, Y_all):.3f}")
    qs = np.quantile(C_all, np.linspace(0, 1, 11))
    cal = [(float(C_all[(C_all >= lo) & (C_all <= hi)].mean()), float(Y_all[(C_all >= lo) & (C_all <= hi)].mean())) for lo, hi in zip(qs[:-1], qs[1:])]
    print("calibration given the 39 m share (mean P, observed) by decile: " + " ".join(f"{p:.2f}/{o:.2f}" for p, o in cal))
    print("within-cell placement IoU on mixed 38.4 m blocks (cell mean exact): " +
          "  ".join(f"{k} {sum(i for i, _ in v) / max(sum(u for _, u in v), 1):.3f}" for k, v in iou.items()))
    print("band-pass std of the 2.4 m masks, sigma 1/2/4/8 sub-cells:")
    for k, v in bnd.items():
        print(f"  {k:9s} " + " ".join(f"{x:.4f}" for x in np.mean(v, 0)))
    cs = np.concatenate(cell_sd)
    print(f"38.4 m block bare share (measured, held-out): mean {cs.mean():.3f}, std {cs.std():.3f}, blocks {len(cs)}")
    json.dump(dict(test=test, auc_P=auc(P_all, Y_all), auc_q=auc(Q_all, Y_all), cal=cal,
                   iou={k: sum(i for i, _ in v) / max(sum(u for _, u in v), 1) for k, v in iou.items()},
                   bands={k: np.mean(v, 0).tolist() for k, v in bnd.items()}),
              open(os.environ.get("STW_SUBCELL_MODEL", f"{D}/model.npz")[:-4] + "_report.json", "w"), indent=1)


if __name__ == "__main__":
    main()
