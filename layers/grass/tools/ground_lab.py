#!/usr/bin/env python3
"""Ground-band CIELAB (D65) of renders and photos, raw and at matched exposure.

ground_lab.py --renders DIR [--views stand,south,...] --refs DIR [--refs DIR ...]
Band: renders rows 0.55-1.0 (lower 45 %), photos rows 0.55-1.0. Matched exposure scales the
render's linear RGB so its mean luminance Y equals the reference set's mean Y, so the a*, b*
and chroma comparison is independent of the camera's exposure (camera-optics-0003)."""
import argparse, glob, json, os
import numpy as np
from PIL import Image


def lin(a):
    a = a / 255.0
    return np.where(a <= 0.04045, a / 12.92, ((a + 0.055) / 1.055) ** 2.4)


M = np.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]])
WP = np.array([0.95047, 1.0, 1.08883])


def lab_of_rgb(rgb):  # mean linear RGB -> Lab
    xyz = M @ rgb / WP
    f = np.where(xyz > (6 / 29) ** 3, np.cbrt(xyz), xyz / (3 * (6 / 29) ** 2) + 4 / 29)
    return np.array([116 * f[1] - 16, 500 * (f[0] - f[1]), 200 * (f[1] - f[2])])


def band_lab(path):
    a = np.asarray(Image.open(path).convert("RGB"), dtype=np.float64)
    h = a.shape[0]
    b = lin(a[int(0.55 * h):]).reshape(-1, 3)
    # Lab per pixel, then mean (what a viewer sees), and mean linear RGB
    xyz = (b @ M.T) / WP
    f = np.where(xyz > (6 / 29) ** 3, np.cbrt(xyz), xyz / (3 * (6 / 29) ** 2) + 4 / 29)
    lab = np.stack([116 * f[:, 1] - 16, 500 * (f[:, 0] - f[:, 1]), 200 * (f[:, 1] - f[:, 2])], 1)
    return lab.mean(0), b.mean(0)


def summarize(paths, scale=1.0):
    labs = []
    for p in paths:
        a = np.asarray(Image.open(p).convert("RGB"), dtype=np.float64)
        h = a.shape[0]
        b = lin(a[int(0.55 * h):]).reshape(-1, 3) * scale
        xyz = (b @ M.T) / WP
        f = np.where(xyz > (6 / 29) ** 3, np.cbrt(xyz), xyz / (3 * (6 / 29) ** 2) + 4 / 29)
        lab = np.stack([116 * f[:, 1] - 16, 500 * (f[:, 0] - f[:, 1]), 200 * (f[:, 1] - f[:, 2])], 1)
        labs.append(lab.mean(0))
    m = np.mean(labs, 0)
    return {"L": round(m[0], 1), "a": round(m[1], 1), "b": round(m[2], 1), "C": round(float(np.hypot(m[1], m[2])), 1)}


def mean_y(paths):
    ys = []
    for p in paths:
        a = np.asarray(Image.open(p).convert("RGB"), dtype=np.float64)
        h = a.shape[0]
        ys.append((lin(a[int(0.55 * h):]).reshape(-1, 3) @ M[1]).mean())
    return float(np.mean(ys))


ap = argparse.ArgumentParser()
ap.add_argument("--renders", required=True)
ap.add_argument("--views", default="stand,south,w1,w2,w3,w4")
ap.add_argument("--refs", action="append", required=True)
a = ap.parse_args()
rp = [os.path.join(a.renders, v + ".png") for v in a.views.split(",") if os.path.exists(os.path.join(a.renders, v + ".png"))]
out = {"render": summarize(rp)}
for d in a.refs:
    fp = sorted(glob.glob(os.path.join(d, "*.jpg")))
    k = os.path.basename(d.rstrip("/"))
    out[k] = summarize(fp)
    out[k + "_matched_render"] = summarize(rp, mean_y(fp) / mean_y(rp))
print(json.dumps(out))
