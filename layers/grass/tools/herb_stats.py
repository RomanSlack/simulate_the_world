#!/usr/bin/env python3
"""Herb-layer ground statistics of photos and renders (grass-0004, flowers-0002).

herb_stats.py [--json OUT] [--mask-out DIR] IMAGE:Y0:Y1[:X0:X1] ...

Each IMAGE is cut to the band of rows Y0..Y1 (and columns X0..X1), fractions of the image
height and width, resized to 768 px wide, and normalised in exposure (linear RGB scaled so
the band's mean luminance is 0.18). Pixels are classed in CIELAB (D65) plus local texture:

  flower   high chroma petal colours: yellow (b* > 48, C > 50), orange (a* > 18, b* > 30),
           blue to purple (b* < -6, C > 14), white (L* > 88, C < 10, textured)
  green    living leaves: a* < -4 and hue 95 to 200 deg
  bare     pale and near neutral, not green: L* > 50 and C* < 12 (soil, crust, rock and
           grey weathered litter between plants; a texture test, v0, found no bare pixels in
           any photo: JPEG grain and pebbles keep the local contrast up)
  shadow   L* < 25: the dark gaps between and inside clumps (depth of the herb layer)
  cured    the rest (cured and curing grass, litter)

Statistics per band:
  share_*          class fractions
  variety_ab       std of a* and b* over 24 px tile means (between-patch colour variety)
  entropy_ab       entropy (bits) of the a*b* histogram, 4-unit bins
  cv_L_{6,12,24,48}  coefficient of variation of tile-mean luminance at 4 tile sizes
                   (patchiness spectrum); patch_slope is the log-log slope of cv vs size
  bare_patch_*     connected bare patches (3 x 3 opening first): count per 100k px, median
                   size (px), and the exceedance slope of sizes above 20 px (power law)
  green_patch_*    same for green patches

Comparable between photos and renders only for bands of similar footprint (the same
distance range and camera height); the README states which bands are matched.
"""
import argparse, json, os, sys
import numpy as np
from PIL import Image
from scipy import ndimage as ndi

M = np.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]])
WP = np.array([0.95047, 1.0, 1.08883])
W = 768


def lin(a):
    a = a / 255.0
    return np.where(a <= 0.04045, a / 12.92, ((a + 0.055) / 1.055) ** 2.4)


def lab(rgb_lin):
    xyz = (rgb_lin @ M.T) / WP
    f = np.where(xyz > (6 / 29) ** 3, np.cbrt(np.maximum(xyz, 0)), xyz / (3 * (6 / 29) ** 2) + 4 / 29)
    return np.stack([116 * f[..., 1] - 16, 500 * (f[..., 0] - f[..., 1]), 200 * (f[..., 1] - f[..., 2])], -1)


def load_band(spec):
    parts = spec.split(":")
    path = parts[0]
    y0, y1 = float(parts[1]), float(parts[2])
    x0, x1 = (float(parts[3]), float(parts[4])) if len(parts) >= 5 else (0.0, 1.0)
    im = Image.open(path).convert("RGB")
    w, h = im.size
    im = im.crop((int(x0 * w), int(y0 * h), int(x1 * w), int(y1 * h)))
    s = W / im.size[0]
    im = im.resize((W, max(8, int(round(im.size[1] * s)))), Image.LANCZOS)
    return path, np.asarray(im, dtype=np.float64)


def classify(a8):
    rgb = lin(a8)
    Y = rgb @ M[1]
    rgb = rgb * (0.18 / max(Y.mean(), 1e-6))
    Y = rgb @ M[1]
    L = lab(np.clip(rgb, 0, None))
    Ls, A, B = L[..., 0], L[..., 1], L[..., 2]
    C = np.hypot(A, B)
    hue = np.degrees(np.arctan2(B, A)) % 360
    m = ndi.uniform_filter(Y, 7)
    m2 = ndi.uniform_filter(Y * Y, 7)
    contrast = np.sqrt(np.maximum(m2 - m * m, 0)) / np.maximum(m, 1e-4)
    flower = ((B > 48) & (C > 50)) | ((A > 18) & (B > 30)) | ((B < -6) & (C > 14)) | ((Ls > 88) & (C < 10) & (contrast > 0.15))
    green = ~flower & (A < -4) & (hue > 95) & (hue < 200)
    bare = ~flower & ~green & (Ls > 50) & (C < 12)
    shadow = ~flower & ~green & ~bare & (Ls < 25)
    cured = ~flower & ~green & ~bare & ~shadow
    return dict(L=Ls, A=A, B=B, C=C, Y=Y, flower=flower, green=green, bare=bare, shadow=shadow, cured=cured)


def tiles(x, t):
    h, w = (x.shape[0] // t) * t, (x.shape[1] // t) * t
    if h == 0 or w == 0:
        return np.array([x.mean()])
    return x[:h, :w].reshape(h // t, t, w // t, t).mean((1, 3)).ravel()


def patches(mask):
    m = ndi.binary_opening(mask, np.ones((3, 3), bool))
    lab_, n = ndi.label(m)
    if n == 0:
        return dict(per100k=0.0, median=0.0, slope=None)
    sz = np.bincount(lab_.ravel())[1:]
    big = np.sort(sz[sz >= 20])[::-1]
    slope = None
    if len(big) >= 8:
        rank = np.arange(1, len(big) + 1)
        slope = float(np.polyfit(np.log(big), np.log(rank), 1)[0])
    return dict(per100k=float(n / mask.size * 1e5), median=float(np.median(sz)), slope=slope)


def stats(a8):
    c = classify(a8)
    out = {f"share_{k}": float(c[k].mean()) for k in ("flower", "green", "bare", "shadow", "cured")}
    out["chroma_p50"] = float(np.median(c["C"]))
    out["L_p10_p90"] = [float(v) for v in np.percentile(c["L"], [10, 90])]
    ta, tb = tiles(c["A"], 24), tiles(c["B"], 24)
    out["variety_ab"] = float(np.hypot(ta.std(), tb.std()))
    h, _, _ = np.histogram2d(c["A"].ravel(), c["B"].ravel(), bins=[np.arange(-40, 61, 4), np.arange(-40, 81, 4)])
    p = h.ravel() / max(h.sum(), 1)
    p = p[p > 0]
    out["entropy_ab"] = float(-(p * np.log2(p)).sum())
    cvs = []
    for t in (6, 12, 24, 48):
        v = tiles(c["Y"], t)
        cv = float(v.std() / max(v.mean(), 1e-6))
        out[f"cv_L_{t}"] = cv
        cvs.append(cv)
    out["patch_slope"] = float(np.polyfit(np.log([6, 12, 24, 48]), np.log(np.maximum(cvs, 1e-6)), 1)[0])
    for k in ("bare", "green"):
        for kk, v in patches(c[k]).items():
            out[f"{k}_patch_{kk}"] = v
    lab_mean = [float(c["L"].mean()), float(c["A"].mean()), float(c["B"].mean())]
    out["lab_mean_norm"] = lab_mean
    return out, c


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("bands", nargs="+")
    ap.add_argument("--json")
    ap.add_argument("--mask-out")
    a = ap.parse_args()
    rows = []
    for spec in a.bands:
        path, a8 = load_band(spec)
        s, c = stats(a8)
        s["spec"] = spec
        rows.append(s)
        if a.mask_out:
            os.makedirs(a.mask_out, exist_ok=True)
            vis = np.zeros(a8.shape, np.uint8)
            vis[c["cured"]] = (190, 160, 90)
            vis[c["bare"]] = (200, 200, 200)
            vis[c["shadow"]] = (30, 30, 30)
            vis[c["green"]] = (40, 140, 40)
            vis[c["flower"]] = (250, 40, 200)
            both = np.concatenate([a8.astype(np.uint8), vis], 0)
            Image.fromarray(both).save(os.path.join(a.mask_out, os.path.basename(path).rsplit(".", 1)[0] + "_cls.jpg"), quality=85)
        print(json.dumps({k: (round(v, 4) if isinstance(v, float) else v) for k, v in s.items()}))
    if a.json:
        with open(a.json, "w") as f:
            json.dump(rows, f, indent=1)


if __name__ == "__main__":
    sys.exit(main())
