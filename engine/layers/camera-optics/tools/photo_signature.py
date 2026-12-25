"""Image-statistics signature of photographs vs live-engine frames (camera-optics-0015).

Per-tile features (256 px tiles at a common 1920 px width, except the JPEG features, which are
measured at the file's own resolution because resizing erases the 8x8 grid):

  band0..band3   log rms of the luminance Laplacian pyramid level k over the tile's mean
                 (display-encoded Y'), k = 0 finest: high-frequency energy by octave
  slope01/12     band0 - band1, band1 - band2 (spectral slope; a soft lens lowers slope01)
  edge           p99 |grad Y'| over p99 of the 5x5 local range: ~1 for 1-px step edges (aliased
                 render), ~0.5 for an optical edge spread over 2 to 3 px
  noise          MAD of the finest diagonal (HH) wavelet over 0.6745 on flat pixels, Y' codes
  cnoise         the same on chroma (Cb, Cr) over noise: chroma noise share
  csoft          finest-band chroma rms over finest-band luma rms (4:2:0 and demosaic soften chroma)
  block          8x8 blockiness: mean |diff| across the grid lines (best of 8 phases) over the
                 median of the other phases (1 = no grid)
  lstd, cmean    std of L*, mean C*ab
  csat_lo/hi     mean C* of pixels with L* < 35 and L* > 65 over cmean (saturation response by
                 luminance)
  lc16           band-pass (box 16 minus box 64) std over mean (local contrast)

Classifier: L2-regularised logistic regression (numpy), leave-one-image-out. Ranking: accuracy
drop when a feature group is removed, and the mean photo probability of render tiles after a
candidate camera model is applied to the renders in numpy (`--sim`).

Usage: python photo_signature.py --out DIR [--sim]   (paths below; nice -n 19, 4 threads)
"""
import argparse
import glob
import io
import json
import os
import sys
from pathlib import Path

import numpy as np
from PIL import Image
from scipy import ndimage

PHOTOS = sorted(glob.glob("/data/stw/refs/valley-view/photos/vv0*.jpg"))
SNOW = os.environ.get("STW_SNOW_REFS", "/home/roman/simulate_the_world/.claude/worktrees/agent-ae894f6eb87981653/bench/references/heldout/snow")
PHOTOS += sorted(glob.glob(SNOW + "/*.jpg"))
W0 = "/home/roman/simulate_the_world/.claude/worktrees/"
RENDERS = os.environ.get("STW_RENDERS", "").split() or [
    W0 + "agent-ad52044912b2b9e1b/out/mountains/l14main/vv009/shot-00000.ppm",
    W0 + "agent-ad52044912b2b9e1b/out/mountains/l14main/vv001/shot-00000.ppm",
    W0 + "agent-ad52044912b2b9e1b/out/mountains/l14main/vv014/shot-00000.ppm",
    W0 + "agent-ad52044912b2b9e1b/out/shadow/a/t2100/shot-00000.ppm",
    W0 + "agent-ad52044912b2b9e1b/out/shadow/a/t2100near/shot-00000.ppm",
    W0 + "agent-ad52044912b2b9e1b/out/shadow/a/t0230/shot-00000.ppm",
    W0 + "agent-ad52044912b2b9e1b/out/shadow/a/t0145near/shot-00000.ppm",
    W0 + "agent-ae894f6eb87981653/out/snow/e5/sunrise_trees_grass/shot-00000.ppm",
    W0 + "agent-ae894f6eb87981653/out/snow/e5/alpenglow_plants/shot-00000.ppm",
    W0 + "agent-ae894f6eb87981653/out/snow/e5/oquirrh_plants/shot-00000.ppm",
    W0 + "agent-ae894f6eb87981653/out/snow/e4/grass_near/shot-00000.ppm",
]
T = 256
FEATS = ["band0", "band1", "band2", "band3", "slope01", "slope12", "edge", "noise", "cnoise", "csoft",
         "block", "lstd", "cmean", "csat_lo", "csat_hi", "lc16"]
GROUPS = {
    "sharpness/MTF": ["band0", "band1", "slope01", "slope12", "edge"],
    "noise": ["noise", "cnoise"],
    "JPEG/demosaic": ["block", "csoft"],
    "tone/colour": ["lstd", "cmean", "csat_lo", "csat_hi"],
    "local contrast": ["band2", "band3", "lc16"],
}


def load(path):
    return np.asarray(Image.open(path).convert("RGB"), dtype=np.float32)


def to_width(a, w=1920):
    if a.shape[1] <= w:
        return a
    h = round(a.shape[0] * w / a.shape[1])
    return np.asarray(Image.fromarray(a.clip(0, 255).astype(np.uint8)).resize((w, h), Image.LANCZOS), dtype=np.float32)


def ycc(a):
    r, g, b = a[..., 0], a[..., 1], a[..., 2]
    y = 0.299 * r + 0.587 * g + 0.114 * b
    return y, 0.564 * (b - y), 0.713 * (r - y)


def lab(a):
    s = a / 255.0
    lin = np.where(s <= 0.04045, s / 12.92, ((s + 0.055) / 1.055) ** 2.4)
    M = np.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]])
    xyz = lin @ M.T / np.array([0.95047, 1.0, 1.08883])
    f = np.where(xyz > 0.008856, np.cbrt(xyz), 7.787 * xyz + 16 / 116)
    L = 116 * f[..., 1] - 16
    return L, 500 * (f[..., 0] - f[..., 1]), 200 * (f[..., 1] - f[..., 2])


def pyramid(y, n=4):
    out, cur = [], y
    for _ in range(n):
        lo = ndimage.gaussian_filter(cur, 1.0)
        out.append(cur - lo)
        cur = lo[::2, ::2]
    return out


def hh(x):
    """Finest diagonal Haar detail (2x2 blocks)."""
    h, w = (x.shape[0] // 2) * 2, (x.shape[1] // 2) * 2
    x = x[:h, :w]
    return (x[0::2, 0::2] - x[0::2, 1::2] - x[1::2, 0::2] + x[1::2, 1::2]) / 2


def blockiness(y):
    dx = np.abs(np.diff(y, axis=1)).mean(axis=0)
    dy = np.abs(np.diff(y, axis=0)).mean(axis=1)
    ph = [dx[p::8].mean() + dy[p::8].mean() for p in range(8)]
    m = max(ph)
    return m / max(np.median([v for v in ph if v != m]), 1e-6)


def tile_feats(a, jpeg_native=None):
    """Features of one RGB tile (display values 0..255). jpeg_native: tile at file resolution."""
    y, cb, cr = ycc(a)
    mean = max(y.mean(), 1.0)
    py = pyramid(y)
    bands = [np.log(np.sqrt((p ** 2).mean()) / mean + 1e-6) for p in py]
    gy, gx = np.gradient(y)
    g = np.hypot(gx, gy)
    rng = ndimage.maximum_filter(y, 5) - ndimage.minimum_filter(y, 5)
    edge = np.percentile(g, 99) / max(np.percentile(rng, 99), 1.0)
    # flat pixels: lowest third of local structure (band1 energy, half resolution like HH)
    s = ndimage.uniform_filter(np.abs(py[1]), 4)
    flat = s <= np.percentile(s, 33)
    d = hh(y)
    fl = flat[: d.shape[0], : d.shape[1]]
    noise = np.median(np.abs(d[fl])) / 0.6745 if fl.any() else np.nan
    dc = np.concatenate([hh(cb)[fl], hh(cr)[fl]]) if fl.any() else np.array([np.nan])
    cnoise = (np.median(np.abs(dc)) / 0.6745) / max(noise, 0.05)
    c0 = np.sqrt(((pyramid(cb, 1)[0]) ** 2).mean() + ((pyramid(cr, 1)[0]) ** 2).mean())
    csoft = np.log(c0 / max(np.sqrt((py[0] ** 2).mean()), 1e-3) + 1e-6)
    j = jpeg_native if jpeg_native is not None else a
    block = blockiness(ycc(j)[0])
    L, A, B = lab(a)
    C = np.hypot(A, B)
    cm = max(C.mean(), 0.5)
    lo, hi = L < 35, L > 65
    csat_lo = C[lo].mean() / cm if lo.sum() > 200 else np.nan
    csat_hi = C[hi].mean() / cm if hi.sum() > 200 else np.nan
    bp = ndimage.uniform_filter(y, 16) - ndimage.uniform_filter(y, 64)
    return [bands[0], bands[1], bands[2], bands[3], bands[0] - bands[1], bands[1] - bands[2], edge,
            np.log(noise + 0.05), np.log(cnoise + 1e-3), csoft, np.log(block), L.std(), cm, csat_lo, csat_hi,
            np.log(bp.std() / mean + 1e-6)]


TOP = 1.0  # fraction of the frame height whose tiles are used (--top)


def image_feats(a_full):
    a = to_width(a_full)
    k = a_full.shape[1] / a.shape[1]
    rows = []
    for ty in range(0, int(a.shape[0] * TOP) - T + 1, T):
        for tx in range(0, a.shape[1] - T + 1, T):
            t = a[ty:ty + T, tx:tx + T]
            if t.mean() < 6 or t.std() < 1.0:
                continue  # black or blank tiles (space, letterbox)
            ny, nx = int(ty * k), int(tx * k)
            # native tile on the file's own 8x8 grid (offsets multiple of 8)
            ny, nx = ny - ny % 8, nx - nx % 8
            jn = a_full[ny:ny + T, nx:nx + T]
            rows.append(tile_feats(t, jn))
    return np.array(rows, dtype=np.float64)


# ---- logistic regression (numpy) ----
def fit_lr(X, y, lam=1.0, it=300):
    w = np.zeros(X.shape[1])
    b = 0.0
    for _ in range(it):  # Newton
        z = X @ w + b
        p = 1 / (1 + np.exp(-z))
        g = X.T @ (p - y) + lam * w
        gb = (p - y).sum()
        Wd = p * (1 - p) + 1e-9
        H = (X * Wd[:, None]).T @ X + lam * np.eye(X.shape[1])
        Hb = Wd.sum()
        w -= np.linalg.solve(H, g)
        b -= gb / Hb
    return w, b


def prep(X, mu=None, sd=None):
    """Standardise; NaN (a tile without dark or bright pixels) becomes the training mean (0)."""
    if mu is None:
        mu, sd = np.nanmean(X, 0), np.nanstd(X, 0) + 1e-9
    Z = (X - mu) / sd
    return np.where(np.isnan(Z), 0.0, Z), mu, sd


def loio(Xs, ys, cols):
    """Leave-one-image-out accuracy at image level (mean tile prob > 0.5) and tile level."""
    n = len(Xs)
    acc_img, acc_tile, ptile = 0, [], []
    for i in range(n):
        tr = [j for j in range(n) if j != i]
        X = np.vstack([Xs[j][:, cols] for j in tr])
        y = np.concatenate([np.full(len(Xs[j]), ys[j]) for j in tr])
        # balance classes by weighting via duplication-free reweighting: subsample majority
        Xn, mu, sd = prep(X)
        w, b = fit_lr(Xn, y)
        Xt, _, _ = prep(Xs[i][:, cols], mu, sd)
        p = 1 / (1 + np.exp(-(Xt @ w + b)))
        acc_tile.append(((p > 0.5) == ys[i]).mean())
        acc_img += int((p.mean() > 0.5) == ys[i])
        ptile.append(p.mean())
    return acc_img / n, float(np.mean(acc_tile)), ptile


# ---- candidate camera models applied to renders (offline, display space approximations) ----
def srgb2lin(a):
    s = a / 255.0
    return np.where(s <= 0.04045, s / 12.92, ((s + 0.055) / 1.055) ** 2.4)


def lin2srgb(l):
    l = np.clip(l, 0, 1)
    return 255 * np.where(l <= 0.0031308, 12.92 * l, 1.055 * l ** (1 / 2.4) - 0.055)


def sim_mtf(a, sigma=0.6):
    l = srgb2lin(a)
    return lin2srgb(np.stack([ndimage.gaussian_filter(l[..., c], sigma) for c in range(3)], -1))


def sim_ca(a, px=1.0):
    """Lateral CA: R magnified, B shrunk by px pixels at the corner (radial scaling)."""
    h, w = a.shape[:2]
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    cy, cx = (h - 1) / 2, (w - 1) / 2
    rmax = np.hypot(cx, cy)
    out = a.copy()
    for c, s in ((0, px / rmax), (2, -px / rmax)):
        out[..., c] = ndimage.map_coordinates(a[..., c], [cy + (yy - cy) / (1 + s), cx + (xx - cx) / (1 + s)], order=1, mode="nearest")
    return out


def sim_noise(a, k=0.0008, read=0.00002, seed=1, chroma=1.0, cross=False):
    """Sensor noise in linear signal: var = k x + read (Foi 2008), at the display's scale. cross:
    the demosaic's 5-tap cross (0.5, 4 x 0.125) renormalised; chroma: share of chroma noise kept."""
    l = srgb2lin(a)
    rng = np.random.default_rng(seed)
    n = rng.standard_normal(l.shape)
    if cross:
        k5 = np.array([[0, .125, 0], [.125, .5, .125], [0, .125, 0]])
        n = np.stack([ndimage.convolve(n[..., c], k5, mode="wrap") for c in range(3)], -1) * 1.78885438
    if chroma != 1.0:
        m = n.mean(-1, keepdims=True)
        n = np.sqrt(3 * (1 - chroma ** 2 * 2 / 3)) * m + chroma * (n - m)
    return lin2srgb(l + n * np.sqrt(k * l + read))


def sim_glare(a, frac=0.03):
    """Veiling glare: frac of energy spread by a wide 1/r^2-like PSF (sum of Gaussians)."""
    l = srgb2lin(a)
    v = sum(wt * np.stack([ndimage.gaussian_filter(l[..., c], s) for c in range(3)], -1) for wt, s in ((0.5, 4), (0.3, 16), (0.2, 64)))
    return lin2srgb((1 - frac) * l + frac * v)


def sim_chroma(a, s=1.5):
    """Chroma PSF: luma kept, chroma (rgb - Y, linear) through a Gaussian of s px."""
    l = srgb2lin(a)
    Y = (l @ np.array([0.2126, 0.7152, 0.0722]))[..., None]
    C = np.stack([ndimage.gaussian_filter((l - Y)[..., c], s) for c in range(3)], -1)
    return lin2srgb(Y + C)


def sim_jpeg(a, q=90, sub=2):
    b = io.BytesIO()
    Image.fromarray(a.clip(0, 255).astype(np.uint8)).save(b, "JPEG", quality=q, subsampling=sub)
    return np.asarray(Image.open(b).convert("RGB"), dtype=np.float32)


def sim_vignette(a, k=-0.35):
    h, w = a.shape[:2]
    yy, xx = np.mgrid[0:h, 0:w]
    r2 = ((xx - w / 2) ** 2 + (yy - h / 2) ** 2) / ((w / 2) ** 2 + (h / 2) ** 2)
    return lin2srgb(srgb2lin(a) * (1 + k * r2)[..., None])


SIMS = {
    "mtf0.6": lambda a: sim_mtf(a, 0.6),
    "mtf0.9": lambda a: sim_mtf(a, 0.9),
    "ca1px": lambda a: sim_ca(a, 1.0),
    "noise_white": lambda a: sim_noise(a),
    "noise_processed": lambda a: sim_noise(a, chroma=0.3, cross=True),
    "glare2%": lambda a: sim_glare(a, 0.02),
    "jpeg90_420": lambda a: sim_jpeg(a, 90, 2),
    "vignette": lambda a: sim_vignette(a),
    "chroma1.5": lambda a: sim_chroma(a, 1.5),
    "engine_model(vig+mtf1.0+chroma1.5+noise0.15)": lambda a: sim_noise(sim_chroma(sim_mtf(sim_vignette(a), 1.0), 1.5), chroma=0.15, cross=True),
    "engine_model+jpeg90_420": lambda a: sim_jpeg(sim_noise(sim_chroma(sim_mtf(sim_vignette(a), 1.0), 1.5), chroma=0.15, cross=True), 90, 2),
}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--sim", action="store_true")
    ap.add_argument("--score", nargs="*", default=[], help="extra renders to score with the classifier trained on photos and RENDERS")
    ap.add_argument("--top", type=float, default=1.0, help="use tiles in the top fraction of each frame only "
                    "(sky and ranges; leaves out foregrounds such as vv001/vv009's railroad ballast)")
    args = ap.parse_args()
    global TOP
    TOP = args.top
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    names, Xs, ys = [], [], []
    for p in PHOTOS:
        names.append(Path(p).stem)
        Xs.append(image_feats(load(p)))
        ys.append(1)
    rend = {}
    for p in RENDERS:
        a = load(p)
        rend[p] = a
        names.append("R:" + Path(p).stem)
        Xs.append(image_feats(a))
        ys.append(0)
    ys = np.array(ys)
    res = {"names": names, "n_tiles": [len(x) for x in Xs]}
    # per-feature summary: median over tiles, photos vs renders
    summ = {}
    for i, f in enumerate(FEATS):
        ph = np.nanmedian(np.concatenate([x[:, i] for x, c in zip(Xs, ys) if c == 1]))
        rd = np.nanmedian(np.concatenate([x[:, i] for x, c in zip(Xs, ys) if c == 0]))
        # separation: |median diff| / pooled within-class IQR
        allp = np.concatenate([x[:, i] for x, c in zip(Xs, ys) if c == 1])
        allr = np.concatenate([x[:, i] for x, c in zip(Xs, ys) if c == 0])
        iqr = 0.5 * (np.nanpercentile(allp, 75) - np.nanpercentile(allp, 25) + np.nanpercentile(allr, 75) - np.nanpercentile(allr, 25))
        summ[f] = {"photo": float(ph), "render": float(rd), "sep": float(abs(ph - rd) / max(iqr, 1e-9))}
    res["features"] = summ
    allc = list(range(len(FEATS)))
    a_img, a_tile, pt = loio(Xs, ys, allc)
    res["loio_all"] = {"img": a_img, "tile": a_tile, "p_photo": dict(zip(names, map(float, pt)))}
    res["drop_group"] = {}
    res["only_group"] = {}
    for g, fs in GROUPS.items():
        keep = [i for i, f in enumerate(FEATS) if f not in fs]
        only = [i for i, f in enumerate(FEATS) if f in fs]
        res["drop_group"][g] = loio(Xs, ys, keep)[:2]
        res["only_group"][g] = loio(Xs, ys, only)[:2]
    if args.sim or args.score:
        # train on all photos and original renders, score transformed renders
        X = np.vstack(Xs)
        y = np.concatenate([np.full(len(x), c) for x, c in zip(Xs, ys)])
        Xn, mu, sd = prep(X)
        w, b = fit_lr(Xn, y)
        res["coef"] = dict(zip(FEATS, map(float, w)))
        res["score"] = {}
        for p in args.score:
            Xt, _, _ = prep(image_feats(load(p)), mu, sd)
            res["score"][p] = float((1 / (1 + np.exp(-(Xt @ w + b)))).mean())
            print("score", p, res["score"][p], flush=True)
        base = []
        sims = {k: [] for k in SIMS} if args.sim else {}
        for p, a in (rend.items() if args.sim else []):
            Xt, _, _ = prep(image_feats(a), mu, sd)
            base.append(float((1 / (1 + np.exp(-(Xt @ w + b)))).mean()))
            for k, fn in (SIMS.items() if args.sim else []):
                Xt, _, _ = prep(image_feats(fn(a)), mu, sd)
                sims[k].append(float((1 / (1 + np.exp(-(Xt @ w + b)))).mean()))
            print("sim", p, flush=True)
        if args.sim:
            res["sim_p_photo"] = {"base": float(np.mean(base)), **{k: float(np.mean(v)) for k, v in sims.items()}}
    json.dump(res, open(out / "signature.json", "w"), indent=1)
    print(json.dumps({k: res[k] for k in res if k not in ("names", "n_tiles")}, indent=1))


if __name__ == "__main__":
    main()
