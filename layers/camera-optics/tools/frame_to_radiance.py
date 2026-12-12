#!/usr/bin/env python3
"""Invert the camera chain of an `stw` frame back to scene radiance, stage by stage
(camera-optics-0004). For comparing a rendered pixel with a physics reference
(libRadtran, the CPU atmosphere model) without mixing in exposure and the tone curve.

    python3 -I frame_to_radiance.py FRAME.png STATS.jsonl --rows 560:720 [--ref R,G,B --white R,G,B]

Chain inverted (layers/camera-optics/shaders/optics.slang, DoRF response, the --stand default):
    png = dorf(1.4677 c),  c = rad * 683 / L_sat * wb,  L_sat = 1.2 * 2^EV100 cd/m^2
(78 / (S q) N^2 / t with q 0.65; vignetting ignored, under 0.6% within 3 deg of the axis).
EV100 and wb come from the last frame line of --stats. Sensor noise averages out over the mask.

Pixel mask: the black-target pixels of a trees-conifer debug render (STW_STAND_DEBUG=6 zeroes
ground pixels before aerial perspective, so what remains there is path radiance only):
pixels in --rows whose blue exceeds green by --blue-over-green and that are darker than --max-png.
"""
import argparse
import json

import numpy as np
from PIL import Image

N_DORF, K_DORF, X_DORF = 1.0976, 0.2343, 1.4677
M709 = np.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]])


def inv_dorf(y):
    kn = K_DORF ** N_DORF
    return (y * kn / (1 + kn - y)) ** (1 / N_DORF) / X_DORF


def dorf(c):
    kn = K_DORF ** N_DORF
    xn = np.minimum(np.maximum(c, 0) * X_DORF, 1) ** N_DORF
    return xn / (xn + kn) * (1 + kn)


def srgb_to_lin(c):
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def lab(rgb_rel_white):
    xyz, w = M709 @ rgb_rel_white, M709 @ np.ones(3)
    t = xyz / w
    f = np.where(t > 0.008856, np.cbrt(t), 7.787 * t + 16 / 116)
    return np.array([116 * f[1] - 16, 500 * (f[0] - f[1]), 200 * (f[1] - f[2])])


def vec(s):
    return np.array([float(x) for x in s.split(",")])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("png")
    ap.add_argument("stats")
    ap.add_argument("--rows", default="0:-1")
    ap.add_argument("--blue-over-green", type=float, default=1.3)
    ap.add_argument("--max-png", type=float, default=0.45, help="max channel value (0..1) for a mask pixel")
    ap.add_argument("--ref", type=vec, help="reference path radiance, W m-2 sr-1 per Rec.709 channel")
    ap.add_argument("--white", type=vec, help="reference white radiance (rock1: sun-facing Lambertian white)")
    a = ap.parse_args()

    frames = [json.loads(l) for l in open(a.stats) if '"type":"frame"' in l]
    f = frames[-1]
    ev, wb = f["ev100"], np.array(f["wb"])
    expo = 683.0 / (1.2 * 2.0 ** ev)  # c per W m-2 sr-1, before wb

    img = np.asarray(Image.open(a.png).convert("RGB")).astype(float) / 255.0
    r0, r1 = (int(x) for x in a.rows.split(":"))
    sub = img[r0:r1].reshape(-1, 3)
    m = (sub[:, 2] > a.blue_over_green * sub[:, 1]) & (sub.max(1) < a.max_png)
    png = np.median(sub[m], axis=0)
    c = inv_dorf(png)
    rad = c / wb / expo
    out = {"ev100": ev, "wb": wb.tolist(), "c_per_radiance": expo, "mask_pixels": int(m.sum()),
           "stage_png": (png * 255).round(1).tolist(), "png_read_as_srgb_lab": lab(srgb_to_lin(png)).round(1).tolist(),
           "stage_sensor_c": c.round(5).tolist(), "stage_before_wb": (c / wb).round(5).tolist(), "radiance": rad.round(4).tolist()}
    if a.white is not None:
        out["radiance_lab_wb_to_white"] = lab(rad / a.white).round(1).tolist()
        out["white_sensor_c"] = (a.white * expo * wb).round(3).tolist()
    if a.ref is not None:
        out["radiance_over_ref"] = (rad / a.ref).round(3).tolist()
        y = dorf(a.ref * expo * wb)
        out["ref_through_chain_png"] = (y * 255).round(1).tolist()
        out["ref_through_chain_read_as_srgb_lab"] = lab(srgb_to_lin(y)).round(1).tolist()
        if a.white is not None:
            out["ref_lab_wb_to_white"] = lab(a.ref / a.white).round(1).tolist()
    print(json.dumps(out, indent=1))


if __name__ == "__main__":
    main()
