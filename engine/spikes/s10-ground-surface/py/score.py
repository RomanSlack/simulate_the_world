"""S10: ground/realism_score. Evaluation only: compares renders with licenced
reference photos in bench/references/heldout/ground/ (gitignored, manifest in
bench/references/ground-manifest.json). The engine never reads them.

Four statistics per image (central square crop, 512 px, luminance from sRGB):
  spectrum   slope of the radially averaged power spectrum of luminance,
             8 to 128 cycles per image (natural images about -2: van der
             Schaaf and van Hateren 1996)
  histogram  101 quantiles of log(L / median L): contrast, shadow mass, highlights
  colour     mean rg chromaticity and log mean-to-median luminance ratio
  texture    Portilla-Simoncelli-style summary (Portilla and Simoncelli 2000;
             Freeman and Simoncelli 2011): log energy of a Gabor bank (4 scales x
             4 orientations) normalised by total, the coefficient of variation of
             each band's energy (sparsity: discrete objects vs noise), and the
             correlation of energy maps across adjacent scales

For each term: d = mean distance render -> references / mean distance between
references (same class). D = mean of the four d. 1.0 means the render is as far
from the photos as the photos are from each other under these statistics.
Ceiling D_c: the same distance for real photos of the class from the other split.
ground/realism_score = mean over sites of min(1, D_c / D): 1.0 means the renders
sit as close to the photos as other real photos of that ground do (higher is better).

Usage: python3 -I score.py --tag base [--split dev|heldout] [--json]
"""

import json
import os
import pickle
import sys

import numpy as np
from PIL import Image
from scipy import signal

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", "..", ".."))
REFDIR = os.path.join(REPO, "bench", "references", "heldout", "ground")
MANIFEST = os.path.join(REPO, "bench", "references", "ground-manifest.json")
OUT = os.path.join(REPO, "out", "s10")
SITE_CLASS = {"talus": "talus", "oak": "oak_litter", "fan": "gravel_fan"}
VIEWS = ["near", "near2", "close", "close2"]
N = 512


def load_lum(path):
    im = Image.open(path).convert("RGB")
    w, h = im.size
    s = min(w, h)
    im = im.crop(((w - s) // 2, (h - s) // 2, (w - s) // 2 + s, (h - s) // 2 + s)).resize((N, N), Image.LANCZOS)
    a = np.asarray(im).astype(np.float64) / 255.0
    lin = np.where(a <= 0.04045, a / 12.92, ((a + 0.055) / 1.055) ** 2.4)
    L = 0.2126 * lin[..., 0] + 0.7152 * lin[..., 1] + 0.0722 * lin[..., 2]
    return lin, L


_GABOR = None


def gabor_bank():
    global _GABOR
    if _GABOR is None:
        bank = []
        for lam in [4, 8, 16, 32]:
            sig = 0.56 * lam
            r = int(3 * sig)
            y, x = np.mgrid[-r:r + 1, -r:r + 1].astype(np.float64)
            for k in range(4):
                th = k * np.pi / 4
                xr = x * np.cos(th) + y * np.sin(th)
                g = np.exp(-(x**2 + y**2) / (2 * sig**2)) * np.exp(1j * 2 * np.pi * xr / lam)
                g -= g.mean()
                g /= np.abs(g).sum()
                bank.append((lam, k, g))
        _GABOR = bank
    return _GABOR


CACHE_FILE = os.path.join(os.environ.get("STW_DATA", "/data/stw"), "spikes", "s10", "ref_features.pkl")
_CACHE = pickle.load(open(CACHE_FILE, "rb")) if os.path.exists(CACHE_FILE) else {}


def features(path):
    key = (path, os.path.getmtime(path))
    if key not in _CACHE:
        _CACHE[key] = _features(path)
    return _CACHE[key]


def _features(path):
    lin, L = load_lum(path)
    L = np.maximum(L, 1e-4)
    # spectrum slope
    Ln = L / L.mean() - 1.0
    w = np.outer(np.hanning(N), np.hanning(N))
    P = np.abs(np.fft.fftshift(np.fft.fft2(Ln * w))) ** 2
    f1 = np.fft.fftshift(np.fft.fftfreq(N)) * N
    fx, fy = np.meshgrid(f1, f1)
    fr = np.hypot(fx, fy)
    edges = 8 * 2 ** (np.arange(0, 4 * 6 + 1) / 6)
    ks, ps = [], []
    for i in range(1, len(edges)):
        m = (fr >= edges[i - 1]) & (fr < edges[i])
        ks.append(np.sqrt(edges[i - 1] * edges[i]))
        ps.append(P[m].mean())
    slope = float(np.polyfit(np.log(ks), np.log(ps), 1)[0])
    # histogram of log contrast
    ll = np.log(L / np.median(L))
    hist = np.quantile(ll, np.linspace(0.005, 0.995, 101))
    # colour
    m = lin.reshape(-1, 3).mean(0)
    rg = m[:2] / m.sum()
    colour = np.array([rg[0], rg[1], np.log(L.mean() / np.median(L))])
    # texture: Gabor energy on log luminance
    lg = np.log(L)
    lg = (lg - lg.mean()) / (lg.std() + 1e-6)
    pad = 64
    lgp = np.pad(lg, pad, mode="reflect")
    en, cv, maps = [], [], {}
    for lam, k, g in gabor_bank():
        e = np.abs(signal.fftconvolve(lgp, g, mode="same")[pad:-pad, pad:-pad]) ** 2
        maps[(lam, k)] = e
        en.append(np.log(e.mean() + 1e-9))
        cv.append(e.std() / (e.mean() + 1e-9))
    en = np.array(en)
    en -= en.mean()
    xs = []
    for k in range(4):
        for lam in [4, 8, 16]:
            a = maps[(lam, k)]
            b = maps[(lam * 2, k)]
            xs.append(np.corrcoef(np.sqrt(a).ravel(), np.sqrt(b).ravel())[0, 1])
    texture = np.concatenate([en, np.log(np.array(cv)), np.array(xs)])
    return {"spectrum": np.array([slope]), "histogram": hist, "colour": colour, "texture": texture}


TERMS = ["spectrum", "histogram", "colour", "texture"]


def dist(a, b, scale):
    return float(np.sqrt(np.mean(((a - b) / scale) ** 2)))


def main():
    tag = sys.argv[sys.argv.index("--tag") + 1] if "--tag" in sys.argv else "base"
    split = sys.argv[sys.argv.index("--split") + 1] if "--split" in sys.argv else "dev"
    with open(MANIFEST) as f:
        man = json.load(f)
    refs = {}
    for e in man["images"]:
        p = os.path.join(REFDIR, e["file"])
        if os.path.exists(p):
            refs.setdefault((e["class"], e["split"]), []).append(features(p))
    # global per-feature scale: std over all reference images
    allf = [f for v in refs.values() for f in v]
    scale = {t: np.std(np.stack([f[t] for f in allf]), axis=0) + 1e-6 for t in TERMS}
    out = {"tag": tag, "split": split, "sites": {}, "ceiling": {}}
    scores = []
    for site, cls in SITE_CLASS.items():
        R = refs.get((cls, split), [])
        if len(R) < 2:
            print(f"{site}: not enough {split} refs for {cls}")
            continue
        base = {t: np.mean([dist(R[i][t], R[j][t], scale[t]) for i in range(len(R)) for j in range(len(R)) if i != j]) for t in TERMS}
        rends = [features(os.path.join(OUT, "views", tag, f"{site}_{v}.png")) for v in VIEWS if os.path.exists(os.path.join(OUT, "views", tag, f"{site}_{v}.png"))]
        if not rends:
            print(f"{site}: no renders for tag {tag}")
            continue
        d = {t: float(np.mean([dist(r[t], q[t], scale[t]) for r in rends for q in R]) / base[t]) for t in TERMS}
        D = float(np.mean(list(d.values())))
        # ceiling: photos of this class from the other split scored against these photos
        H = refs.get((cls, "heldout" if split == "dev" else "dev"), [])
        dc = {t: float(np.mean([dist(r[t], q[t], scale[t]) for r in H for q in R]) / base[t]) for t in TERMS}
        Dc = float(np.mean(list(dc.values())))
        out["ceiling"][site] = {"D": Dc, "terms": dc}
        s = min(1.0, Dc / D)
        scores.append(s)
        out["sites"][site] = {"D": D, "score": s, "terms": d, "n_refs": len(R), "n_views": len(rends)}
        print(f"{site:6s} D={D:.3f} score={s:.3f} " + " ".join(f"{t}={d[t]:.2f}" for t in TERMS) + f"   ceiling D={Dc:.3f}")
    refkeys = {k: v for k, v in _CACHE.items() if k[0].startswith(REFDIR)}
    with open(CACHE_FILE, "wb") as f:
        pickle.dump(refkeys, f)
    out["realism_score"] = float(np.mean(scores)) if scores else None
    out["mean_D"] = float(np.mean([v["D"] for v in out["sites"].values()])) if scores else None
    print(f"ground/realism_score[{tag},{split}] = {out['realism_score']:.4f}" if scores else "no score")
    with open(os.path.join(OUT, f"score_{tag}_{split}.json"), "w") as f:
        json.dump(out, f, indent=1)


if __name__ == "__main__":
    main()
