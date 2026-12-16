#!/usr/bin/env python3
"""camera-optics-0012: darkest 1% of the shaded north slope in vv014 (rows 50-86%, columns
67-100%) over the sky at 18-22 deg in the same columns, G channel, DoRF-linear (engine frames:
their exact chain); plus the darkest pixels' display Lab. Exposure and white balance cancel.

    python3 -I vv014_shade_box.py IMAGE [IMAGE ...]
"""
import math
import sys
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
from dull_metrics import lab_img, regions  # noqa: E402
from frame_to_radiance import inv_dorf, srgb_to_lin  # noqa: E402

PITCH, FOVV = 14.637, 16.342

for p in sys.argv[1:]:
    img = np.asarray(Image.open(p).convert("RGB")).astype(float) / 255
    H, W = img.shape[:2]
    lin = inv_dorf(np.minimum(img, 0.999))
    lab = lab_img(srgb_to_lin(img))
    reg = regions(lab)
    f = (H / 2) / math.tan(math.radians(FOVV / 2))
    row = lambda e: int(H / 2 - f * math.tan(math.radians(e - PITCH)))  # noqa: E731
    box = np.zeros(img.shape[:2], bool)
    box[int(0.5 * H):int(0.86 * H), int(0.67 * W):] = True
    box &= ~reg["sky"]
    Y = lin[..., 1]
    m = box & (Y <= np.percentile(Y[box], 1))
    band = np.zeros_like(box)
    band[row(22):row(18), int(0.67 * W):] = True
    band &= reg["sky"]
    d, s = lin[m].mean(0), np.median(lin[band], 0)
    print(f"{p}: dark/sky G {d[1] / s[1]:.3f}  dark Lab {lab[m].mean(0).round(1).tolist()}  box p25 Lab {lab[box & (Y <= np.percentile(Y[box], 25))].mean(0).round(1).tolist()}")
