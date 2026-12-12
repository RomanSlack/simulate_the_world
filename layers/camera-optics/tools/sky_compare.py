#!/usr/bin/env python3
"""Photo-matched sky comparison in display space (camera-optics-0003).

    python3 -I sky_compare.py PHOTO RENDER [RENDER...] --box x0,y0,x1,y1

The box (fractions of width and height) must be clear sky in the photo and in the renders.
Per image: median CIELAB L*, C*, hue in the box, and the display-linear luminance ratio
photo / render (what a viewer sees; both at the photo's EXIF exposure).
"""
import sys

import numpy as np
from PIL import Image

sys.path.insert(0, __file__.rsplit("/", 1)[0])
from frame_stats import lab  # noqa: E402

args = [a for a in sys.argv[1:] if not a.startswith("--")]
box = [float(x) for x in sys.argv[sys.argv.index("--box") + 1].split(",")]
args.remove(sys.argv[sys.argv.index("--box") + 1])


def box_stats(path):
    im = Image.open(path).convert("RGB")
    im.thumbnail((960, 960))
    v = np.asarray(im, dtype=np.float64) / 255.0
    h, w = v.shape[:2]
    v = v[int(box[1] * h):int(box[3] * h), int(box[0] * w):int(box[2] * w)].reshape(-1, 3)
    lin = np.where(v <= 0.04045, v / 12.92, ((v + 0.055) / 1.055) ** 2.4)
    L = lab(lin)
    y = float(np.median(lin @ np.array([0.2126729, 0.7151522, 0.072175])))
    m = np.median(L, 0)
    return dict(L=round(float(m[0]), 1), C=round(float(np.hypot(m[1], m[2])), 1), h=round(float(np.degrees(np.arctan2(m[2], m[1])) % 360), 1), Y=y)


ref = box_stats(args[0])
print(args[0].rsplit("/", 1)[-1], {k: v for k, v in ref.items() if k != "Y"})
for a in args[1:]:
    s = box_stats(a)
    print(a, {k: v for k, v in s.items() if k != "Y"}, "photo/render Y", round(ref["Y"] / s["Y"], 3), "C ratio", round(ref["C"] / s["C"], 3))
