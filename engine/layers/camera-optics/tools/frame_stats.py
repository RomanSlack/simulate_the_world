#!/usr/bin/env python3
"""Whole-frame CIELAB statistics of display images (camera-optics-0003).

    python3 -I frame_stats.py IMG... [--box x0,y0,x1,y1 (fractions)] [--json]

Per image: L* mean, p5, p50, p95, chroma C*ab mean, and the same for the lower half
(ground) and upper part (sky above the horizon is scene-dependent, so the halves are only
a coarse split). sRGB decoded, D65.
"""
import json
import sys

import numpy as np
from PIL import Image


def lab(rgb):
    m = np.array([[0.4124564, 0.3575761, 0.1804375], [0.2126729, 0.7151522, 0.0721750], [0.0193339, 0.1191920, 0.9503041]])
    xyz = np.clip(rgb, 0, 1) @ m.T / np.array([0.95047, 1.0, 1.08883])
    f = np.where(xyz > (6 / 29) ** 3, np.cbrt(xyz), xyz / (3 * (6 / 29) ** 2) + 4 / 29)
    return np.stack([116 * f[..., 1] - 16, 500 * (f[..., 0] - f[..., 1]), 200 * (f[..., 1] - f[..., 2])], -1)


def stats(L):
    c = np.hypot(L[..., 1], L[..., 2])
    l0 = L[..., 0]
    return dict(L_mean=round(float(l0.mean()), 1), L_p5=round(float(np.percentile(l0, 5)), 1), L_p50=round(float(np.median(l0)), 1),
                L_p95=round(float(np.percentile(l0, 95)), 1), C_mean=round(float(c.mean()), 1))


def image_stats(path, box=None):
    im = Image.open(path).convert("RGB")
    im.thumbnail((960, 960))
    v = np.asarray(im, dtype=np.float64) / 255.0
    if box:
        h, w = v.shape[:2]
        v = v[int(box[1] * h):int(box[3] * h), int(box[0] * w):int(box[2] * w)]
    L = lab(np.where(v <= 0.04045, v / 12.92, ((v + 0.055) / 1.055) ** 2.4))
    h = L.shape[0]
    return dict(frame=stats(L), lower=stats(L[h // 2:]))


if __name__ == "__main__":
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    box = None
    if "--box" in sys.argv:
        box = [float(x) for x in sys.argv[sys.argv.index("--box") + 1].split(",")]
        args.remove(sys.argv[sys.argv.index("--box") + 1])
    res = {a: image_stats(a, box) for a in args}
    if "--json" in sys.argv:
        print(json.dumps(res, indent=1))
    else:
        for a, r in res.items():
            print(a.rsplit("/", 1)[-1], r["frame"], "lower", r["lower"])
