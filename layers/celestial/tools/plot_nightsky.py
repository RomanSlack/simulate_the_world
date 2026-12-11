#!/usr/bin/env python3
"""Label and encode the all-sky render of `celestial-sky render`.

Input: raw little-endian f32 RGB radiance (W m^-2 sr^-1 per Rec.709 channel),
SIZE x SIZE, azimuthal equidistant fisheye (zenith centre, north up, east left).
One fixed exposure: display value = radiance x 683 lm/W / L_WHITE, where
L_WHITE (cd/m^2) is stated on the image; then a film-like shoulder
1 - exp(-x) per channel and sRGB encoding.

Usage: python plot_nightsky.py IN.f32 SIZE L_WHITE "TITLE" OUT.jpg
"""
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFont


def srgb(x):
    x = np.clip(x, 0, 1)
    return np.where(x <= 0.0031308, 12.92 * x, 1.055 * x ** (1 / 2.4) - 0.055)


def main():
    path, size, l_white, title, out = sys.argv[1], int(sys.argv[2]), float(sys.argv[3]), sys.argv[4], sys.argv[5]
    rad = np.fromfile(path, "<f4").reshape(size, size, 3).astype(np.float64)
    x = rad * 683.0 / l_white
    img = srgb(1 - np.exp(-np.maximum(x, 0)))
    im = Image.fromarray((img * 255 + 0.5).astype(np.uint8))
    pad_top, pad_bottom = 70, 118
    canvas = Image.new("RGB", (size, size + pad_top + pad_bottom), (0, 0, 0))
    canvas.paste(im, (0, pad_top))
    d = ImageDraw.Draw(canvas)
    try:
        font = ImageFont.truetype("DejaVuSans.ttf", 17)
        small = ImageFont.truetype("DejaVuSans.ttf", 14)
    except OSError:
        font = small = ImageFont.load_default()
    c = size / 2
    d.ellipse([1, pad_top + 1, size - 2, pad_top + size - 2], outline=(90, 90, 90))
    for lab, (dx, dy) in {"N": (0, -1), "S": (0, 1), "E": (-1, 0), "W": (1, 0)}.items():
        d.text((c + dx * (c - 22) - 6, pad_top + c + dy * (c - 22) - 9), lab, fill=(200, 200, 120), font=font)
    d.text((10, 8), title, fill=(230, 230, 230), font=font)
    d.text((10, 36), f"Fixed long exposure: display 1.0 = {l_white:g} cd/m^2 (luminance), film-like shoulder 1-exp(-x), sRGB.",
           fill=(180, 180, 180), font=small)
    notes = [
        "Absolute radiance outside the atmosphere: no extinction, airglow, zodiacal light or terrain (atmosphere's job);",
        "planets not drawn yet (Jupiter, near opposition in Gemini, is missing). Stars V < 8 are points (Hipparcos, Tycho-2);",
        "all fainter starlight is the Gaia DR3 map (HEALPix order 8, 13.7 arcmin). Fisheye: zenith centre, horizon circle.",
    ]
    for i, t in enumerate(notes):
        d.text((10, pad_top + size + 10 + 20 * i), t, fill=(170, 170, 170), font=small)
    canvas.save(out, quality=88)


if __name__ == "__main__":
    main()
