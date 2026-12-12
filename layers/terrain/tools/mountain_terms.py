#!/usr/bin/env python3
"""Mountain shading-contrast terms (terrain-0031).

Band-pass contrast of linear luminance on the Wasatch faces in owner-view renders, and the same
for reference photos resampled to the owner view's angular scale (27 px/deg, fov 40 at 1080
rows). Bands are differences of Gaussians (sigma 0.5-1, 1-2, 2-4, 4-8 px) as std over mean;
at 15 km one pixel is about 10 m.

Engine boxes in the owner view (`--stand 40.701214,-111.858794,156,2 --fov 40 --size 1920x1080`):
twin = Olympus to Twin Peaks faces (x 330-700, y 430-500), lone = the ridge toward Lone Peak
(x 760-1100, y 420-480). Photo boxes are mountain faces clear of wires and trees (fractions).

    mountain_terms.py RUN_DIR/shot-00000.ppm [...]   (the run name is the parent directory)
"""
import math
import sys

import numpy as np
from PIL import Image
from scipy import ndimage

PHOTOS = "/data/stw/refs/valley-view/photos"
SIG = (0.5, 1, 2, 4, 8)
# photo: (vertical fov deg from EXIF focal length and the sensor height, boxes x0, y0, x1, y1)
PH = {
    "vv001": (2 * math.degrees(math.atan(4.29 / 2 / 19.2)), [(0.0, 0.22, 0.32, 0.40), (0.60, 0.07, 0.70, 0.17)]),  # DSC-H2, 1/2.5"
    "vv003": (2 * math.degrees(math.atan(4.55 / 2 / 9.0)), [(0.38, 0.44, 0.55, 0.57), (0.88, 0.46, 1.0, 0.57)]),  # DSC-H300, 1/2.3"
    "vv009": (2 * math.degrees(math.atan(4.55 / 2 / 10.8)), [(0.36, 0.02, 0.64, 0.16)]),
}


def lum_of(rgb):
    c = rgb.astype(np.float64) / 255.0
    lin = np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
    return lin @ np.array([0.2126, 0.7152, 0.0722])


def bands(lum, m):
    m2 = ndimage.binary_erosion(m, iterations=2)
    mean = lum[m2].mean()
    g = {s: ndimage.gaussian_filter(lum, s) for s in SIG}
    return [round(float((g[a] - g[b])[m2].std() / mean), 4) for a, b in zip(SIG[:-1], SIG[1:])]


def main():
    print("bands at 27 px/deg: 1-2, 2-4, 4-8, 8-16 px")
    for n in sys.argv[1:]:
        a = lum_of(np.asarray(Image.open(n).convert("RGB")))
        tw = np.zeros(a.shape, bool)
        tw[430:500, 330:700] = True
        lo = np.zeros(a.shape, bool)
        lo[420:480, 760:1100] = True
        print(n.split("/")[-2].ljust(16), "twin", bands(a, tw), "lone", bands(a, lo))
    for pid, (fov, boxes) in PH.items():
        im = Image.open(f"{PHOTOS}/{pid}.jpg").convert("RGB")
        s = (1080 / 40) / (im.size[1] / fov)
        im = im.resize((round(im.size[0] * s), round(im.size[1] * s)), Image.LANCZOS)
        a = lum_of(np.asarray(im))
        h, w = a.shape
        m = np.zeros(a.shape, bool)
        for x0, y0, x1, y1 in boxes:
            m[int(y0 * h):int(y1 * h), int(x0 * w):int(x1 * w)] = True
        print(pid.ljust(16), bands(a, m))


if __name__ == "__main__":
    main()
