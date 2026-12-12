#!/usr/bin/env python3
"""Lit canopy vs the vv014 photo, relative, in display radiance (trees-conifer-0019).

    python3 -I canopy_band.py NAME=RENDER.png [NAME=RENDER.png ...] [--ev 13.8846] [--photo-ev 11.94]

Renders: fixed exposure (`--exif`), solved pose, 1920x1285. Each image is inverted through
the DoRF curve (layers/camera-optics/tools/frame_to_radiance.py) and scaled by 2^EV100, then
compared in the lower-slope band (rows 62 to 93%) relative to its own lit terrain. The
photo's exif gives a radiance about 4x below the engine's, so absolute levels are not used.

Regions are vv014_score's (lighting-gi-0010), with its "forest" renamed green: it is green
chroma, not trees (the engine's bare grass scores 41%). Tree cover is counted by hand on
gridded 3x crops (gallery 1014).
"""
import argparse
import os
from pathlib import Path

import numpy as np
from PIL import Image
from scipy import ndimage

PHOTO = Path(os.environ.get("STW_DATA", "/data/stw")) / "refs/valley-view/photos/vv014.jpg"
N_DORF, K_DORF, X_DORF = 1.0976, 0.2343, 1.4677


def inv_dorf(y):
    kn = K_DORF ** N_DORF
    return (y * kn / (1 + kn - y)) ** (1 / N_DORF) / X_DORF


def srgb_to_linear(c):
    c = c / 255.0
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def lab(rgb8):
    lin = srgb_to_linear(rgb8.astype(np.float64))
    m = np.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]])
    xyz = lin @ m.T / np.array([0.95047, 1.0, 1.08883])
    f = np.where(xyz > 216 / 24389, np.cbrt(xyz), (24389 / 27 * xyz + 16) / 116)
    L = 116 * f[..., 1] - 16
    a = 500 * (f[..., 0] - f[..., 1])
    b = 200 * (f[..., 1] - f[..., 2])
    return np.stack([L, a, b], -1), lin @ np.array([0.2126, 0.7152, 0.0722])


def segment(rgb8):
    labi, Y = lab(rgb8)
    H, W = Y.shape
    L, a, b = labi[..., 0], labi[..., 1], labi[..., 2]
    skyish = (b < -15) & (L > 35) & (a > -12)
    # skyline: first row from the top where a 5-px vertical run is not sky
    notsky = ~skyish
    run = ndimage.uniform_filter1d(notsky.astype(np.float32), 5, axis=0, origin=-2) > 0.99
    first = np.where(run.any(0), run.argmax(0), H)
    rows = np.arange(H)[:, None]
    sky = rows < first[None, :]
    terrain = (~sky) & (rows < int(H * 0.93))
    med = np.median(Y[terrain])
    shade = terrain & (Y < 0.5 * med)
    lit = terrain & ~shade
    C = np.hypot(a, b)
    rock = lit & (L >= 50) & (C <= 22) & (a > -4)
    green = lit & ~rock & ((a <= -6) | ((L < 40) & (a <= -2)))
    other = lit & ~rock & ~green
    return dict(sky=sky, terrain=terrain, shade=shade, rock=rock, green=green, other=other), labi, Y, first



def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("renders", nargs="+")
    ap.add_argument("--ev", type=float, default=13.8846, help="EV100 of the renders (--exif 11,0.008,100)")
    ap.add_argument("--photo-ev", type=float, default=11.94, help="EV100 of the photo exif (5.6, 1/125, ISO 100)")
    a = ap.parse_args()
    runs = [("photo", str(PHOTO), a.photo_ev)] + [(r.split("=")[0], r.split("=")[1], a.ev) for r in a.renders]
    for name, path, ev in runs:
        rgb = np.asarray(Image.open(path).convert("RGB"))
        seg, _, _, _ = segment(rgb)
        rad = inv_dorf(rgb / 255.0) * 2.0 ** ev
        H = rgb.shape[0]
        band = np.zeros(rgb.shape[:2], bool)
        band[int(0.62 * H) : int(0.93 * H)] = True
        t = seg["terrain"] & band
        lit = t & ~seg["shade"]
        g = seg["green"] & band
        vl, vg = rad[lit].mean(0), rad[g].mean(0)
        print(
            f"{name:10s} shade {(seg['shade'] & band).sum() / t.sum():.3f} green {g.sum() / t.sum():.3f} "
            f"green/lit {np.round(vg / vl, 2)} green g/r {vg[1] / vg[0]:.2f} b/r {vg[2] / vg[0]:.2f}"
        )


if __name__ == "__main__":
    main()
