#!/usr/bin/env python3
"""Display-space sky and haze statistics from hand-picked boxes (atmosphere-0013).

    python3 -I regions.py BOXES.json OUT.json

BOXES.json: {"<image path>": {"sky_top": [x0, y0, x1, y1], "sky_ridge": [...], "ridge": [...],
            "kind": "photo"|"render", "label": "..."}, ...} with boxes as fractions of width
and height. Per image: CIELAB (D65, sRGB decode) median of each box, and the ridge-vs-sky
contrast in linear light, (Y_ridge - Y_sky) / Y_sky, with the display value linearised by
the inverse of the DoRF digital-camera median (the curve both photos and `--response dorf`
renders are assumed to share; for the stand-in renders it is a stated approximation).
"""
import json
import sys

import numpy as np
from PIL import Image

N, K = 1.0976, 0.2343
M = np.array([[0.4124564, 0.3575761, 0.1804375], [0.2126729, 0.7151522, 0.0721750], [0.0193339, 0.1191920, 0.9503041]])
D65 = np.array([0.95047, 1.0, 1.08883])


def srgb_dec(v):
    return np.where(v <= 0.04045, v / 12.92, ((v + 0.055) / 1.055) ** 2.4)


def dorf_inv(v):
    kn = K**N
    v = np.clip(v, 1e-6, 0.999)
    return (v * kn / (1 + kn - v)) ** (1 / N)


def lab(rgb_lin):
    xyz = rgb_lin @ M.T / D65
    f = np.where(xyz > (6 / 29) ** 3, np.cbrt(xyz), xyz / (3 * (6 / 29) ** 2) + 4 / 29)
    L, a, b = 116 * f[..., 1] - 16, 500 * (f[..., 0] - f[..., 1]), 200 * (f[..., 1] - f[..., 2])
    return np.stack([L, a, b, np.hypot(a, b), np.degrees(np.arctan2(b, a)) % 360], -1)


def main():
    boxes = json.load(open(sys.argv[1]))
    out = {}
    for path, b in boxes.items():
        im = np.asarray(Image.open(path).convert("RGB")).astype(float) / 255
        h, w = im.shape[:2]
        res = {"label": b.get("label", path), "kind": b.get("kind")}
        y = {}
        for name in ("sky_top", "sky_ridge", "ridge"):
            if name not in b:
                continue
            x0, y0, x1, y1 = b[name]
            px = im[int(y0 * h):int(y1 * h), int(x0 * w):int(x1 * w)].reshape(-1, 3)
            med = np.median(px, 0)
            res[name] = {"srgb": (med * 255).round(1).tolist(), "lab": lab(srgb_dec(med)).round(2).tolist()}
            y[name] = float(dorf_inv(med) @ M[1])
        if "ridge" in y and "sky_ridge" in y:
            res["ridge_contrast_lin"] = round((y["ridge"] - y["sky_ridge"]) / y["sky_ridge"], 3)
        if "sky_top" in y and "sky_ridge" in y:
            res["sky_top_over_ridge_lin"] = round(y["sky_top"] / y["sky_ridge"], 3)
        out[path] = res
    json.dump(out, open(sys.argv[2], "w"), indent=1)
    for p, r in out.items():
        print(r["label"], {k: (v["lab"][:1] + v["lab"][3:] if isinstance(v, dict) else v) for k, v in r.items() if k not in ("label", "kind")})


if __name__ == "__main__":
    main()
