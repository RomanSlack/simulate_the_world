#!/usr/bin/env python3
"""camera-optics-0010: what "dull" is, engine frame vs matched photo, in display and in
scene-linear terms, by region.

    python3 -I dull_metrics.py ENGINE.png ENGINE.stats.jsonl PHOTO.jpg --exif N,T,ISO [--json OUT]

Both images are scaled to 1080 rows (the views share the vertical FOV), decoded as sRGB for
display metrics (what the viewer sees), and classified with the same rules into sky (column
scan from the top while the pixel is blue and light), shade (L* < 22), vegetation (green-yellow
hue) and bare/rock (the rest).

Scene-linear: the engine frame is inverted to radiance (frame_to_radiance: DoRF, wb, exposure);
the photo is inverted with the same DoRF median curve and its EXIF exposure (the population
camera curve stands in for the unknown per-camera curve, camera-optics-0003). Region ratios to
the sky and linear chromaticity saturation are independent of exposure and white balance gains;
what differs there is the scene. What differs in display but not in linear is the camera.
"""
import argparse
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter, binary_erosion

sys.path.insert(0, str(Path(__file__).resolve().parent))
from frame_to_radiance import inv_dorf, srgb_to_lin, M709

SCALES = [2, 4, 8, 16, 32, 64]


def lab_img(lin):
    xyz = lin @ M709.T
    w = M709 @ np.ones(3)
    t = xyz / w
    f = np.where(t > 0.008856, np.cbrt(np.maximum(t, 0)), 7.787 * t + 16 / 116)
    return np.stack([116 * f[..., 1] - 16, 500 * (f[..., 0] - f[..., 1]), 200 * (f[..., 1] - f[..., 2])], -1)


def load(path, rows=1080):
    im = Image.open(path).convert("RGB")
    s = rows / im.height
    im = im.resize((round(im.width * s), rows), Image.LANCZOS)
    return np.asarray(im).astype(np.float64) / 255.0


def regions(lab):
    L, a, b = lab[..., 0], lab[..., 1], lab[..., 2]
    skyish = (b < -6) & (L > 35) & (a < 12)
    H, W = L.shape
    sky = np.zeros_like(skyish)
    # column scan from the top, allowing small gaps (clouds count as sky when bright and grey)
    cloud = (L > 75) & (np.hypot(a, b) < 12)
    ok = skyish | cloud
    run = np.cumprod(ok, axis=0).astype(bool)
    sky = run
    shade = (~sky) & (L < 22)
    hue = np.degrees(np.arctan2(b, a)) % 360
    veg = (~sky) & (~shade) & (hue > 95) & (hue < 200) & (np.hypot(a, b) > 5)
    rock = (~sky) & (~shade) & (~veg)
    return {"sky": sky, "veg": veg, "rock": rock, "shade": shade}


def local_contrast(L, mask):
    m = binary_erosion(mask, iterations=4)
    out = {}
    prev = gaussian_filter(L, 1.0)
    for s in SCALES:
        g = gaussian_filter(L, s)
        band = prev - g
        prev = g
        out[str(s)] = float(band[m].std()) if m.sum() > 100 else None
    return out


def stats(disp, rad):
    lin = srgb_to_lin(disp)
    lab = lab_img(lin)
    reg = regions(lab)
    ground = ~reg["sky"]
    Y = lin @ M709[1]
    Yr = rad @ M709[1]
    L = lab[..., 0]
    C = np.hypot(lab[..., 1], lab[..., 2])
    o = {"frac": {k: float(v.mean()) for k, v in reg.items()}}
    if ground.sum() > 100:
        p = np.percentile(Y[ground], [1, 5, 50, 95])
        o["ground_display"] = {"L_p1": float(np.percentile(L[ground], 1)), "L_p5": float(np.percentile(L[ground], 5)),
                               "L_p50": float(np.percentile(L[ground], 50)), "L_p95": float(np.percentile(L[ground], 95)),
                               "Y_p95_over_p5": float(p[3] / max(p[1], 1e-6)), "C_mean": float(C[ground].mean())}
        q = np.percentile(Yr[ground], [5, 95])
        o["ground_linear_p95_over_p5"] = float(q[1] / max(q[0], 1e-9))
        o["local_contrast_L"] = local_contrast(L, ground)
    sky_rad = np.median(rad[reg["sky"]], 0) if reg["sky"].sum() > 100 else None
    o["regions"] = {}
    for k, m in reg.items():
        if m.sum() < 500:
            continue
        r = np.median(rad[m], 0)
        chrom = rad[m] / np.maximum(rad[m].sum(1, keepdims=True), 1e-9)
        sat = float(np.median(np.abs(chrom - 1 / 3).sum(1)))  # linear chromaticity distance from neutral
        o["regions"][k] = {"L": float(np.median(L[m])), "a": float(np.median(lab[..., 1][m])), "b": float(np.median(lab[..., 2][m])),
                           "C": float(np.median(C[m])), "lin_sat": sat,
                           "rad_G": float(r[1]), "rad_G_over_sky": float(r[1] / sky_rad[1]) if sky_rad is not None else None,
                           "rad_rgb_norm": (r / r[1]).round(3).tolist()}
    return o


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("engine")
    ap.add_argument("stats")
    ap.add_argument("photo")
    ap.add_argument("--exif", required=True, help="N,T,ISO of the photo")
    ap.add_argument("--json")
    a = ap.parse_args()
    f = [json.loads(l) for l in open(a.stats) if '"type":"frame"' in l][-1]
    e = load(a.engine)
    e_rad = inv_dorf(e) / np.array(f["wb"]) / (683.0 / (1.2 * 2.0 ** f["ev100"]))
    n, t, iso = (float(x) for x in a.exif.split(","))
    ev = np.log2(n * n / t) - np.log2(iso / 100)
    p = load(a.photo)
    # photo: DoRF population curve; the photo's own (unknown) white balance stays in its rgb
    p_rad = inv_dorf(np.minimum(p, 0.999)) / (683.0 / (1.2 * 2.0 ** ev))
    out = {"engine": stats(e, e_rad), "photo": stats(p, p_rad), "engine_ev100": f["ev100"], "photo_ev100": ev}
    s = json.dumps(out, indent=1)
    if a.json:
        open(a.json, "w").write(s)
    print(s)


if __name__ == "__main__":
    main()
