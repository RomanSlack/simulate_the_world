#!/usr/bin/env python3
"""Crown lighting statistics (trees-broadleaf-0004) for photo crops and live-engine crops.

    crown_stats.py IMAGE X0 Y0 X1 Y1 [--mask MASK.png] [--json]

IMAGE is an sRGB still (photo or engine). The crop box should hold one crown (or a row of
crowns) and little else. Tree pixels: with --mask, the STW_TREE_DEBUG=1 render of the same
view (trees flat red); without, every non-sky pixel in the box (photos: crop above the ground).

Reported, over tree pixels, in linear luminance Y (Rec.709) so exposure cancels:
  p90_p10     ratio of the 90th to the 10th percentile: sunlit side against shaded side
  p75_p25     the same for the quartiles (robust where shadows clip to black)
  dark_frac   share of tree pixels darker than 0.25 x p90 (dark interior and shaded side)
  bg_bright, bg_dark   b/g of the brightest and darkest quartiles (summed rgb, linear):
                       the shaded side is lit by blue sky, so b/g rises there
  rg_bright, rg_dark   r/g likewise (sunlit cottonwood is yellow-green: r/g up)
  sat          HSV saturation of the mean sRGB colour of the tree pixels
  L_*, C_*, h_*  CIELAB (D65) of the brightest / darkest quartile's mean and of the whole
               crown's mean, after scaling linear rgb so the crown's median Y is 0.18
               (exposure matching); C is chroma, h hue angle in degrees
  hole_frac    sky pixels inside the filled crown silhouette (closing at W/25, then fill)
  clump        std of log Y in the band W/40 to W/10 (W the crown width in px), the
               leaf-clump texture, normalised convolution inside the tree pixels
"""
import json
import sys

import numpy as np
from PIL import Image
from scipy import ndimage as ndi


def lin(s):
    s = s / 255.0
    return np.where(s <= 0.04045, s / 12.92, ((s + 0.055) / 1.055) ** 2.4)


def lab(rgb):
    """CIELAB (D65) of a linear Rec.709 colour."""
    M = np.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]])
    xyz = M @ rgb / np.array([0.9505, 1.0, 1.089])
    f = np.where(xyz > 0.008856, np.cbrt(xyz), 7.787 * xyz + 16 / 116)
    L, a, b = 116 * f[1] - 16, 500 * (f[0] - f[1]), 200 * (f[1] - f[2])
    return L, float(np.hypot(a, b)), float(np.degrees(np.arctan2(b, a)) % 360)


def stats(img, box, mask=None):
    x0, y0, x1, y1 = box
    rgb8 = np.asarray(img.convert("RGB"), dtype=np.float64)[y0:y1, x0:x1]
    rgb = lin(rgb8)
    Y = rgb @ np.array([0.2126, 0.7152, 0.0722])
    r, g, b = rgb8[..., 0], rgb8[..., 1], rgb8[..., 2]
    sky = (b > r * 1.12) & (b > g * 1.02) & (rgb8.mean(-1) > 90)
    if mask is not None:
        m8 = np.asarray(mask.convert("RGB"), dtype=np.float64)[y0:y1, x0:x1]
        tree = (m8[..., 0] > 1.6 * m8[..., 1] + 8) & (m8[..., 0] > 1.6 * m8[..., 2] + 8)
    else:
        tree = ~sky
    n = int(tree.sum())
    if n < 50:
        return {"n": n}
    cols = np.where(tree.any(0))[0]
    W = max(int(cols[-1] - cols[0] + 1), 8)
    yt = Y[tree]
    p10, p50, p90 = np.percentile(yt, [10, 50, 90])
    q25, q75 = np.percentile(yt, [25, 75])
    hi = tree & (Y >= q75)
    lo = tree & (Y <= q25)
    s_hi = rgb[hi].sum(0)
    s_lo = rgb[lo].sum(0)
    mean8 = rgb8[tree].mean(0)
    sat = float((mean8.max() - mean8.min()) / max(mean8.max(), 1e-6))
    rad = max(W // 25, 1)
    filled = ndi.binary_fill_holes(ndi.binary_closing(tree, structure=np.ones((2 * rad + 1, 2 * rad + 1)), border_value=0))
    inside = filled & ~tree
    hole = float((inside & sky).sum() / max(filled.sum(), 1))
    # clump band: log Y, normalised convolution inside the tree pixels
    ly = np.log(np.maximum(Y, 1e-5)) * tree
    t = tree.astype(np.float64)

    def blur(s):
        num = ndi.gaussian_filter(ly, s)
        den = ndi.gaussian_filter(t, s)
        return num / np.maximum(den, 1e-6)

    band = blur(max(W / 40, 0.5)) - blur(W / 10)
    core = tree & (ndi.gaussian_filter(t, W / 10) > 0.5)
    clump = float(band[core].std()) if core.sum() > 20 else float("nan")
    # CIELAB after exposure matching: linear rgb scaled so the crown's median Y is 0.18.
    e = 0.18 / max(p50, 1e-6)
    Lb, Cb, hb = lab(rgb[hi].mean(0) * e)
    Ld, Cd, hd = lab(rgb[lo].mean(0) * e)
    _, Cm, hm = lab(rgb[tree].mean(0) * e)
    return {
        "n": n,
        "L_bright": float(Lb), "C_bright": Cb, "h_bright": hb,
        "L_dark": float(Ld), "C_dark": Cd, "h_dark": hd,
        "C_mean": Cm, "h_mean": hm,
        "W_px": W,
        "Y50": float(p50),
        "p90_p10": float(p90 / max(p10, 1e-6)),
        "p75_p25": float(q75 / max(q25, 1e-6)),
        "dark_frac": float((yt < 0.25 * p90).mean()),
        "bg_bright": float(s_hi[2] / s_hi[1]),
        "bg_dark": float(s_lo[2] / s_lo[1]),
        "rg_bright": float(s_hi[0] / s_hi[1]),
        "rg_dark": float(s_lo[0] / s_lo[1]),
        "sat": sat,
        "hole_frac": hole,
        "clump": clump,
    }


def main():
    a = sys.argv[1:]
    mask = None
    if "--mask" in a:
        i = a.index("--mask")
        mask = Image.open(a[i + 1])
        del a[i : i + 2]
    js = "--json" in a
    a = [x for x in a if x != "--json"]
    img = Image.open(a[0])
    box = tuple(int(v) for v in a[1:5])
    s = stats(img, box, mask)
    if js:
        print(json.dumps(s))
    else:
        print(" ".join(f"{k}={v:.3f}" if isinstance(v, float) else f"{k}={v}" for k, v in s.items()))


if __name__ == "__main__":
    main()
