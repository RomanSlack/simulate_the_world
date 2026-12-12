#!/usr/bin/env python3
"""camera-optics-0012: exposure-independent shade ratios in a frame or a photo.

    python3 -I shade_ratio.py IMAGE --pitch P --fov V [--stats STATS.jsonl] [--rows-frac 0.0:0.92]

Linearises with the DoRF median curve (an engine frame: exact, its own chain; a photo: the
camera population's curve), removes the engine's AWB gains if --stats is given, and reports for
non-sky pixels: the darkest 1% (mean linear RGB of the pixels below the p1 luminance), the
p95, and the sky at 18 to 22 deg elevation in the middle 40% of the width; ratios dark/sky,
dark/p95 in G, and the darkest pixels' Lab (display, read as sRGB).
"""
import argparse
import json
import math
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
from dull_metrics import lab_img, regions  # noqa: E402
from frame_to_radiance import inv_dorf, srgb_to_lin  # noqa: E402
from PIL import Image  # noqa: E402


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("image")
    ap.add_argument("--pitch", type=float, required=True)
    ap.add_argument("--fov", type=float, required=True)
    ap.add_argument("--stats")
    ap.add_argument("--rows-frac", default="0.0:0.92")
    ap.add_argument("--sky-el", default="18:22")
    a = ap.parse_args()
    img = np.asarray(Image.open(a.image).convert("RGB")).astype(float) / 255
    H, W = img.shape[:2]
    lin = inv_dorf(np.minimum(img, 0.999))
    if a.stats:
        f = [json.loads(l) for l in open(a.stats) if '"type":"frame"' in l][-1]
        lin = lin / np.array(f["wb"])
    lab = lab_img(srgb_to_lin(img))
    reg = regions(lab)
    r0, r1 = (int(float(x) * H) for x in a.rows_frac.split(":"))
    ground = ~reg["sky"]
    ground[:r0] = False
    ground[r1:] = False
    Y = lin[..., 1]
    t = np.percentile(Y[ground], 1)
    dark = ground & (Y <= t)
    d = lin[dark].mean(0)
    p95 = np.percentile(Y[ground], 95)
    fpx = (H / 2) / math.tan(math.radians(a.fov / 2))
    e0, e1 = (float(x) for x in a.sky_el.split(":"))
    rows = [int(H / 2 - fpx * math.tan(math.radians(e - a.pitch))) for e in (e1, e0)]
    band = np.zeros_like(ground)
    band[max(rows[0], 0):max(rows[1], 0), int(0.3 * W):int(0.7 * W)] = True
    band &= reg["sky"]
    s = np.median(lin[band], 0) if band.sum() > 100 else np.full(3, np.nan)
    out = {"dark_rgb_rel_G": (d / d[1]).round(3).tolist(), "dark_over_sky_G": float(d[1] / s[1]), "dark_over_p95_G": float(d[1] / p95),
           "dark_lab": lab[dark].mean(0).round(1).tolist(), "sky_px": int(band.sum()), "sky_rgb_rel_G": (s / s[1]).round(3).tolist()}
    print(json.dumps(out))


if __name__ == "__main__":
    main()
