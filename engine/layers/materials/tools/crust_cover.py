"""Counts crust cover on rock in a picture: shares of grey-black crust, brown-black varnish and
grey-green lichen against the bare rock around them (ADR 0146).

  crust_cover.py [FILE x0,y0,x1,y1 ...]   without arguments: the photo boxes behind crust_site

Photos are evaluation only (/data/stw/refs). A dark pixel is 14 L* under the box's median, so cast
shadows count as crust: choose boxes in even light.
"""

import os
import sys

import numpy as np
from PIL import Image
from scipy import ndimage as nd

REFS = os.environ.get("STW_DATA", "/data/stw") + "/refs/"
BOXES = [
    ("steep slab, Olympus", "olympus/ascent-14.jpg", (990, 340, 1200, 720)),
    ("slab under the overhang", "olympus/ascent-14.jpg", (1230, 270, 1400, 480)),
    ("water-worn floor", "olympus/ascent-15.jpg", (560, 680, 900, 920)),
    ("varnished slab", "olympus/ascent-15.jpg", (0, 480, 200, 860)),
    ("crest blocks, left", "olympus/ascent-18.jpg", (0, 700, 230, 930)),
    ("crest blocks, middle", "olympus/ascent-18.jpg", (350, 580, 480, 760)),
    ("crest blocks, right", "olympus/ascent-18.jpg", (690, 620, 890, 860)),
    ("polished slab, Blanche", "blanche/14.jpg", (20, 340, 260, 560)),
]


def lab(a):
    a = a / 255.0
    lin = np.where(a <= 0.04045, a / 12.92, ((a + 0.055) / 1.055) ** 2.4)
    m = np.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]])
    x = lin @ m.T / np.array([0.9505, 1.0, 1.089])
    f = np.where(x > 0.008856, np.cbrt(x), 7.787 * x + 16 / 116)
    return np.stack([116 * f[..., 1] - 16, 500 * (f[..., 0] - f[..., 1]), 200 * (f[..., 1] - f[..., 2])], -1)


def cover(path, box):
    l, a, b = np.moveaxis(lab(np.asarray(Image.open(path).convert("RGB").crop(box), float)), -1, 0)
    low = l < np.median(l) - 14
    dark = low & (np.hypot(a, b) < 14)
    patches, n = nd.label(nd.binary_opening(dark))
    size = nd.sum(dark, patches, range(1, n + 1)) if n else np.zeros(1)
    return {
        "dark": dark.mean(),
        "varnish": (low & ~dark).mean(),
        "green": ((a < 1) & (b > 4) & ~low).mean(),
        "yellow": ((a < 0) & (b > 22) & (l > 40)).mean(),
        "patch px": np.sqrt((size**2).sum() / max(size.sum(), 1)),
    }


if __name__ == "__main__":
    a = sys.argv[1:]
    rows = [(f"{f} {b}", f, tuple(map(int, b.split(",")))) for f, b in zip(a[::2], a[1::2])] or [(n, REFS + f, b) for n, f, b in BOXES]
    for name, f, box in rows:
        print(f"{name:26}", "  ".join(f"{k} {v:.3f}" if k != "patch px" else f"{k} {v:.0f}" for k, v in cover(f, box).items()))
