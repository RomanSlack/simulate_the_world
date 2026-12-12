"""Crown clumping statistics from the 1 m lidar CHM, and the same statistics of the stand's crown
placement simulated in map view, to fit the stand's clumping (owner on vv014: "the trees are too
speckly; in real life they are more clumped"; lead: match the CHM's statistics).

Canopy mask: CHM >= 2 m where the lidar has returns. Region: 30 m blocks of the tiles around
vv014's forested face (E 432-437 km, N 4498-4505 km) by lidar cover bin (share of CHM >= 2 m in the
block), split into class 1 (rock1's class-1 cell list, crowns over rock) and the rest. Statistics
over each region (masked, so edges do not count):
  g_r     pair correlation of the canopy mask at r m: P(both canopy) / cover^2 (1: no clumping)
  lac_b   gliding-box lacunarity at b m
  iso_a   share of canopy area in patches under 30 m^2 (single isolated crowns)
  big_a   share of canopy area in patches over 300 m^2
  gap_10  share of the region more than 10 m from canopy

The simulation draws the stand as stand.slang does in map view: crowns on a jittered 4 m lattice
(CROWN_CELL_M) of radius R_CROWN, kept with probability pe for the Boolean density of the in-clump
cover c_in = cover / occ, members only where the clump field (octaves 8, 16, 32 m, amplitude
wavelength^EXP, Gaussian, as OCT_W..PIXEL_CLUMP_MAX_W) is above its occ quantile.

  python chm_clumping.py chm OUT.json CELLS1.json           (pod: CHM_DIR)
  python chm_clumping.py cells OUT.json CELLS1.json     (unbinned lidar vs Poisson crowns at its 38 m cell cover)
  python chm_clumping.py fit OUT.json CELLS1.json       (clumping variants at the lidar's cell cover, class 1)
  python chm_clumping.py sim OUT.json [occ rule list]
"""
import json
import os
import sys

import numpy as np
from scipy import ndimage

CHM_DIR = os.environ.get("CHM_DIR", "/workspace/stw/derived/geology/lidar_canopy/v2/chm1m")
BOX = (432, 437, 4498, 4505)
BINS = [(0.1, 0.3), (0.3, 0.5), (0.5, 0.7), (0.7, 0.9)]
GR = (2, 4, 8, 16, 32)
LB = (5, 10, 20)


def stats(c, R):
    """c canopy mask, R region mask (1 m grid). Sums for pooling: pair counts and box moments."""
    c = c & R
    cf, rf = c.astype(float), R.astype(float)
    H, W = c.shape
    F = lambda a: np.fft.rfft2(a, s=(2 * H, 2 * W))  # noqa: E731
    cc = np.fft.irfft2(F(cf) * np.conj(F(cf)), s=(2 * H, 2 * W))
    rr = np.fft.irfft2(F(rf) * np.conj(F(rf)), s=(2 * H, 2 * W))
    yy, xx = np.meshgrid(np.fft.fftfreq(2 * H) * 2 * H, np.fft.fftfreq(2 * W) * 2 * W, indexing="ij")
    rp = np.hypot(yy, xx)
    out = {"n": float(rf.sum()), "c": float(cf.sum())}
    for g in GR:
        ring = np.abs(rp - g) < 0.75
        out[f"pp_{g}"] = float(cc[ring].sum())
        out[f"rr_{g}"] = float(rr[ring].sum())
    for b in LB:
        s = ndimage.uniform_filter(cf, b)
        w = ndimage.uniform_filter(rf, b)
        v = (w > 0.99) & R
        q = s[v]
        out[f"m1_{b}"], out[f"m2_{b}"], out[f"nb_{b}"] = float(q.sum()), float((q * q).sum()), float(v.sum())
    lab, n = ndimage.label(c)
    if n:
        a = np.bincount(lab.ravel())[1:].astype(float)
        out["iso"], out["big"] = float(a[a < 30].sum()), float(a[a > 300].sum())
    else:
        out["iso"] = out["big"] = 0.0
    edt = ndimage.distance_transform_edt(~c)
    out["gap"] = float((edt[R] > 10).sum())
    return out


def pool(rows):
    t = {}
    for r in rows:
        for k, v in r.items():
            t[k] = t.get(k, 0.0) + v
    if not t or t["n"] < 5000:
        return None
    p = t["c"] / t["n"]
    o = {"cover": p, "n_m2": t["n"]}
    for g in GR:
        o[f"g_{g}"] = (t[f"pp_{g}"] / max(t[f"rr_{g}"], 1)) / (p * p)
    for b in LB:
        m = t[f"m1_{b}"] / max(t[f"nb_{b}"], 1)
        o[f"lac_{b}"] = (t[f"m2_{b}"] / max(t[f"nb_{b}"], 1)) / max(m * m, 1e-9)
    o["iso_a"], o["big_a"], o["gap_10"] = t["iso"] / t["c"], t["big"] / t["c"], t["gap"] / t["n"]
    return o


def chm(out, cells_path):
    from pyproj import Transformer
    tr = Transformer.from_crs("EPSG:4326", "EPSG:26912", always_xy=True)
    cl = np.array(json.load(open(cells_path)), float)
    ce, cn = tr.transform(cl[:, 1], cl[:, 0])
    acc = {}
    import re
    for f in sorted(x for x in os.listdir(CHM_DIR) if re.fullmatch(r"\d{3}_\d{4}\.npz", x)):
        e, n = int(f[:3]), int(f[4:8])
        if not (BOX[0] <= e < BOX[1] and BOX[2] <= n < BOX[3]):
            continue
        z = np.load(f"{CHM_DIR}/{f}")
        can, have = z["can"], z["have"] > 0
        ux0, uy1 = float(z["ux0"]), float(z["uy1"])
        H, W = can.shape
        c = (can >= 2.0) & have
        # class-1 mask: 38 m squares around the cells' centres
        k1 = np.zeros((H, W), bool)
        jj, ii = np.floor(ce - ux0).astype(int), np.floor(uy1 - cn).astype(int)
        sel = (ii >= 0) & (jj >= 0) & (ii < H) & (jj < W)
        k1[ii[sel], jj[sel]] = True
        k1 = ndimage.binary_dilation(k1, np.ones((38, 38), bool))
        cov = ndimage.uniform_filter(c.astype(float), 30)
        ok = ndimage.binary_erosion(have, iterations=3)
        for cls, km in (("class1", k1), ("other", ~k1)):
            for lo, hi in BINS:
                R = ok & km & (cov >= lo) & (cov < hi)
                if R.sum() < 2000:
                    continue
                acc.setdefault(f"{cls} {lo}-{hi}", []).append(stats(c, R))
        print(f, flush=True)
    res = {k: pool(v) for k, v in acc.items()}
    json.dump(res, open(out, "w"), indent=1)
    for k, v in res.items():
        print(k, v and {a: round(b, 3) for a, b in v.items()})


def clumped_at_cells(cov_cell, cell_m, rng, r_of_c, occ_of_c, octs, exp_, z=None):
    """stand.slang's crowns with clumps: per crown the cell's cover c, occupancy occ(c), the
    in-clump cover min(c / occ, 0.9), kept where the clump field (octaves `octs` m, amplitude
    wavelength^exp_, unit variance) is above its 1 - occ quantile (Gaussian)."""
    from scipy.stats import norm
    H, W = cov_cell.shape[0] * cell_m, cov_cell.shape[1] * cell_m
    if z is None:
        z = np.zeros((H, W))
        for lam in octs:
            w = ndimage.gaussian_filter(rng.standard_normal((H, W)), lam / 4.0, mode="wrap")
            w -= ndimage.gaussian_filter(w, lam / 2.0, mode="wrap")
            z += (lam ** exp_) * w / w.std()
        z /= z.std()
    m = np.zeros((H, W), bool)
    X, Y = np.meshgrid(np.arange(0, W, 4.0), np.arange(0, H, 4.0))
    X = X + rng.random(X.shape) * 4
    Y = Y + rng.random(Y.shape) * 4
    c = np.clip(cov_cell[(Y // cell_m).astype(int), (X // cell_m).astype(int)], 0, 0.9)
    occ = np.clip(occ_of_c(c), 1e-3, 1.0)
    cin = np.minimum(c / occ, 0.9)
    r = r_of_c(c)
    lam = -np.log(1 - cin) / (np.pi * r * r)
    zi = z[np.clip(Y.astype(int), 0, H - 1), np.clip(X.astype(int), 0, W - 1)]
    keep = (rng.random(X.shape) < np.minimum(lam * 16, 1)) & ((occ >= 0.999) | (zi > norm.ppf(1 - occ)))
    yy, xx = np.mgrid[-4:5, -4:5]
    for x, y, rr in zip(X[keep].astype(int), Y[keep].astype(int), r[keep]):
        if 4 <= y < H - 4 and 4 <= x < W - 4:
            m[y - 4:y + 5, x - 4:x + 5] |= (xx * xx + yy * yy) <= rr * rr
    return m


def fit(out, cells_path):
    """Variants of the stand's clumping on class 1 at the lidar's cell cover, against the lidar."""
    import re
    from pyproj import Transformer
    tr = Transformer.from_crs("EPSG:4326", "EPSG:26912", always_xy=True)
    cl = np.array(json.load(open(cells_path)), float)
    ce, cn = tr.transform(cl[:, 1], cl[:, 0])
    VAR = {
        "none": (lambda c: np.ones_like(c), (8, 16, 32), 0.5),
        "sqrt 8-32 e0.5 (off-rock now)": (lambda c: np.maximum(np.sqrt(c), c / 0.9), (8, 16, 32), 0.5),
        "sqrt 8-16 e0.5": (lambda c: np.maximum(np.sqrt(c), c / 0.9), (8, 16), 0.5),
        "sqrt 8 only": (lambda c: np.maximum(np.sqrt(c), c / 0.9), (8,), 0.5),
        "1.5c 8-16 e0.5": (lambda c: np.minimum(np.maximum(1.5 * c, c / 0.9), 1), (8, 16), 0.5),
        "c^0.75 8-16 e0.5": (lambda c: np.maximum(c ** 0.75, c / 0.9), (8, 16), 0.5),
        "c^0.75 8 only": (lambda c: np.maximum(c ** 0.75, c / 0.9), (8,), 0.5),
    }
    acc = {}
    tiles = [x for x in sorted(os.listdir(CHM_DIR)) if re.fullmatch(r"\d{3}_\d{4}\.npz", x)]
    tiles = [t for t in tiles if BOX[0] <= int(t[:3]) < BOX[1] and BOX[2] <= int(t[4:8]) < BOX[3]]
    for f in tiles:
        z = np.load(f"{CHM_DIR}/{f}")
        can, have = z["can"], z["have"] > 0
        ux0, uy1 = float(z["ux0"]), float(z["uy1"])
        c = ((can >= 2.0) & have)[:1064, :1064]
        ok = ndimage.binary_erosion(have, iterations=3)[:1064, :1064]
        k1 = np.zeros(c.shape, bool)
        jj, ii = np.floor(ce - ux0).astype(int), np.floor(uy1 - cn).astype(int)
        sel = (ii >= 0) & (jj >= 0) & (ii < 1064) & (jj < 1064)
        k1[ii[sel], jj[sel]] = True
        if k1.sum() < 20:
            continue
        k1 = ndimage.binary_dilation(k1, np.ones((38, 38), bool))
        R = ok & k1 & (ndimage.uniform_filter(c.astype(float), 38) > 0.05)
        if R.sum() < 5000:
            continue
        cc = c.reshape(28, 38, 28, 38).mean((1, 3))
        acc.setdefault("lidar", []).append(stats(c, R))
        for name, (oc, octs, e) in VAR.items():
            rng = np.random.default_rng(int(f[:3]) * 10000 + int(f[4:8]))
            acc.setdefault(name, []).append(stats(clumped_at_cells(cc, 38, rng, lambda x: 1.3 + 1.6 * x, oc, octs, e), R))
        print(f, flush=True)
    res = {k: pool(v) for k, v in acc.items()}
    json.dump(res, open(out, "w"), indent=1)
    for k, v in res.items():
        print(k.ljust(32), v and " ".join(f"{a} {b:.3f}" for a, b in v.items() if a != "n_m2"))


def poisson_at_cells(cov_cell, cell_m, rng, r_of_c):
    """Crowns as stand.slang draws class 1 without clumps: per 38 m cell its cover c, crowns of
    radius r(c) on the 4 m jittered lattice kept with pe (Boolean density for c), so the clumping
    is only the cell cover map's."""
    H, W = cov_cell.shape[0] * cell_m, cov_cell.shape[1] * cell_m
    m = np.zeros((H, W), bool)
    g = np.arange(0, H, 4.0)
    X, Y = np.meshgrid(np.arange(0, W, 4.0), g)
    X = X + rng.random(X.shape) * 4
    Y = Y + rng.random(Y.shape) * 4
    c = np.clip(cov_cell[(Y // cell_m).astype(int), (X // cell_m).astype(int)], 0, 0.9)
    r = r_of_c(c)
    lam = -np.log(1 - c) / (np.pi * r * r)
    keep = rng.random(X.shape) < np.minimum(lam * 16, 1)
    yy, xx = np.mgrid[-4:5, -4:5]
    for x, y, rr in zip(X[keep].astype(int), Y[keep].astype(int), r[keep]):
        if 4 <= y < H - 4 and 4 <= x < W - 4:
            m[y - 4:y + 5, x - 4:x + 5] |= (xx * xx + yy * yy) <= rr * rr
    return m


def cells(out, cells_path):
    """Unbinned: lidar canopy over the class-1 region (and the rest) vs Poisson crowns at the
    lidar's own 38 m cell cover (what the stand draws on class 1 today)."""
    import re
    from pyproj import Transformer
    tr = Transformer.from_crs("EPSG:4326", "EPSG:26912", always_xy=True)
    cl = np.array(json.load(open(cells_path)), float)
    ce, cn = tr.transform(cl[:, 1], cl[:, 0])
    rng = np.random.default_rng(7)
    acc = {}
    for f in sorted(x for x in os.listdir(CHM_DIR) if re.fullmatch(r"\d{3}_\d{4}\.npz", x)):
        e, n = int(f[:3]), int(f[4:8])
        if not (BOX[0] <= e < BOX[1] and BOX[2] <= n < BOX[3]):
            continue
        z = np.load(f"{CHM_DIR}/{f}")
        can, have = z["can"], z["have"] > 0
        ux0, uy1 = float(z["ux0"]), float(z["uy1"])
        c = ((can >= 2.0) & have)[:1064, :1064]
        ok = ndimage.binary_erosion(have, iterations=3)[:1064, :1064]
        k1 = np.zeros(c.shape, bool)
        jj, ii = np.floor(ce - ux0).astype(int), np.floor(uy1 - cn).astype(int)
        sel = (ii >= 0) & (jj >= 0) & (ii < 1064) & (jj < 1064)
        k1[ii[sel], jj[sel]] = True
        k1 = ndimage.binary_dilation(k1, np.ones((38, 38), bool))
        cc = c.reshape(28, 38, 28, 38).mean((1, 3))
        sim_m = poisson_at_cells(cc, 38, rng, lambda x: 1.3 + 1.6 * x)
        for cls, km in (("class1", k1), ("other", ~k1)):
            R = ok & km & (ndimage.uniform_filter(c.astype(float), 38) > 0.05)
            if R.sum() < 5000:
                continue
            acc.setdefault(f"{cls} lidar", []).append(stats(c, R))
            acc.setdefault(f"{cls} poisson-at-cells", []).append(stats(sim_m, R))
        print(f, flush=True)
    res = {k: pool(v) for k, v in acc.items()}
    json.dump(res, open(out, "w"), indent=1)
    for k, v in res.items():
        print(k, v and {a: round(b, 3) for a, b in v.items()})


def octave_field(n, rng, exp_):
    """Clump field over n x n m at 1 m: octaves 8, 16, 32 m (Gaussian noise band-passed at each
    wavelength), amplitude wavelength^exp_, normalised to unit variance."""
    z = np.zeros((n, n))
    for lam in (8, 16, 32):
        w = ndimage.gaussian_filter(rng.standard_normal((n, n)), lam / 4.0, mode="wrap")
        w -= ndimage.gaussian_filter(w, lam / 2.0, mode="wrap")
        z += (lam ** exp_) * w / w.std()
    return z / z.std()


def sim_stand(cover, occ, r=2.5, exp_=0.5, n=600, seed=1):
    rng = np.random.default_rng(seed)
    cell = 4.0
    c_in = min(cover / occ, 0.9)
    lam = -np.log(1 - c_in) / (np.pi * r * r)
    pe = min(lam * cell * cell, 1.0)
    g = np.arange(0, n, cell)
    X, Y = np.meshgrid(g, g)
    X = (X + rng.random(X.shape) * cell).ravel()
    Y = (Y + rng.random(Y.shape) * cell).ravel()
    keep = rng.random(X.shape) < pe
    if occ < 0.999:
        z = octave_field(n, rng, exp_)
        thr = np.quantile(z, 1 - occ)
        keep &= z[np.clip(Y.astype(int), 0, n - 1), np.clip(X.astype(int), 0, n - 1)] > thr
    m = np.zeros((n, n), bool)
    yy, xx = np.mgrid[-4:5, -4:5]
    disk = (xx * xx + yy * yy) <= r * r
    for x, y in zip(X[keep].astype(int), Y[keep].astype(int)):
        y0, x0 = y - 4, x - 4
        if 0 <= y0 and 0 <= x0 and y0 + 9 <= n and x0 + 9 <= n:
            m[y0:y0 + 9, x0:x0 + 9] |= disk
    return m


def sim(out):
    res = {}
    R = np.zeros((600, 600), bool)
    R[20:-20, 20:-20] = True
    for cover in (0.2, 0.4, 0.6):
        for occ_name, occ in (("none (on rock now)", 1.0), ("sqrt (off rock now)", max(np.sqrt(cover), cover / 0.9)),
                              ("cover^0.75", cover ** 0.75), ("1.5 cover", min(1.5 * cover, 1.0)), ("1.25 cover", min(1.25 * cover, 1.0))):
            for exp_ in (0.5, 1.0):
                if occ_name.startswith("none") and exp_ > 0.5:
                    continue
                st = pool([stats(sim_stand(cover, occ, exp_=exp_, seed=s), R) for s in (1, 2)])
                key = f"cover {cover} occ {occ_name} ({occ:.2f}) exp {exp_}"
                res[key] = st
                print(key, {a: round(b, 3) for a, b in st.items()}, flush=True)
    json.dump(res, open(out, "w"), indent=1)


if __name__ == "__main__":
    if sys.argv[1] == "chm":
        chm(sys.argv[2], sys.argv[3])
    elif sys.argv[1] == "fit":
        fit(sys.argv[2], sys.argv[3])
    elif sys.argv[1] == "cells":
        cells(sys.argv[2], sys.argv[3])
    else:
        sim(sys.argv[2])
