"""terrain-0016: CIELAB of the mountain band in Valley View stills, and the same for reference photos.

Engine stills: `stw --stand LAT,LON,H,2 --fov 40` at 1920 x 1080 (pitch 2, 40 deg vertical). The
band is every non-sky pixel above elevation 1.5 deg (the valley floor ends about there); sky is
found per column from the top as the run of rows whose 5-row mean colour changes by less than
4 Lab units over 3 rows, starting blue (the ridge is a jump of 10 or more). Each column's band is split at its middle row into an upper half
(ridges, rock) and a lower half (slopes). The mask is taken from the first image given and
reused for the others (same camera), so before and after compare the same pixels.

Photos: hand-picked rectangles (fractions of the frame) of mountain slope and rock, listed in
PHOTO_BOXES with what they show.

Prints JSON: per image and part, mean L, a, b (D65, sRGB decoded) and pixel count.
Usage: python3 vv_mountain_lab.py BEFORE.png AFTER.png [...] [--photos DIR] [--mask-out PNG]
"""
import argparse
import json
from pathlib import Path

import numpy as np
from PIL import Image

PITCH, FOV = 2.0, 40.0
ELEV_MIN = 1.5
# (x0, y0, x1, y1) as fractions of width and height
PHOTO_BOXES = {
    "vv014": {  # Mount Olympus west face, 11 June 2008, about 3 km
        "lower": (0.00, 0.66, 1.00, 0.93),  # green slopes (oak, maple, conifer)
        "upper": (0.30, 0.30, 0.78, 0.53),  # grey quartzite
    },
    "vv007": {  # Lone Peak from the FrontRunner, 6 July 2016, about 13 km
        "lower": (0.10, 0.445, 0.55, 0.485),
        "upper": (0.33, 0.385, 0.52, 0.43),
    },
}


def srgb_to_lab(rgb8):
    c = rgb8.astype(np.float64) / 255.0
    lin = np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
    m = np.array([[0.4124564, 0.3575761, 0.1804375], [0.2126729, 0.7151522, 0.0721750], [0.0193339, 0.1191920, 0.9503041]])
    xyz = lin @ m.T / np.array([0.95047, 1.0, 1.08883])
    f = np.where(xyz > (6 / 29) ** 3, np.cbrt(xyz), xyz / (3 * (6 / 29) ** 2) + 4 / 29)
    return np.stack([116 * f[..., 1] - 16, 500 * (f[..., 0] - f[..., 1]), 200 * (f[..., 1] - f[..., 2])], axis=-1)


def band_mask(lab):
    h, w = lab.shape[:2]
    f = (h / 2) / np.tan(np.radians(FOV / 2))
    y = np.arange(h)
    elev = PITCH + np.degrees(np.arctan((h / 2 - y) / f))
    ymax = int(np.searchsorted(-elev, -ELEV_MIN))  # first row below ELEV_MIN
    sky = np.zeros((h, w), bool)
    for x in range(w):
        col = lab[:ymax, x]
        if col[0, 2] > -5:  # not sky at the top: mountain fills the column
            continue
        k = np.ones(5) / 5  # dithering: compare 5-row means, 3 rows apart
        sm = np.stack([np.convolve(col[:, c], k, mode="same") for c in range(3)], axis=-1)
        step = np.linalg.norm(sm[6:] - sm[3:-3], axis=-1)
        brk = np.flatnonzero(step > 4.0) + 3
        top = brk[0] + 1 if brk.size else ymax
        sky[:top, x] = True
    band = ~sky
    band[ymax:] = False
    upper = np.zeros_like(band)
    for x in range(w):
        rows = np.flatnonzero(band[:, x])
        if rows.size >= 4:
            upper[rows[: rows.size // 2], x] = True
    lower = band & ~upper
    return {"band": band, "upper": upper, "lower": lower}


def stats(lab, m):
    v = lab[m]
    return {"L": round(float(v[:, 0].mean()), 1), "a": round(float(v[:, 1].mean()), 1), "b": round(float(v[:, 2].mean()), 1), "px": int(m.sum())}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("images", nargs="+")
    ap.add_argument("--photos", default=None)
    ap.add_argument("--mask-out", default=None)
    ap.add_argument("--box", default=None, help="x0,y0,x1,y1 fractions: one fixed box instead of the band mask")
    a = ap.parse_args()
    out = {}
    masks = None
    for p in a.images:
        lab = srgb_to_lab(np.asarray(Image.open(p).convert("RGB")))
        if a.box:
            x0, y0, x1, y1 = (float(v) for v in a.box.split(","))
            h, w = lab.shape[:2]
            m = np.zeros((h, w), bool)
            m[int(y0 * h):int(y1 * h), int(x0 * w):int(x1 * w)] = True
            masks = {"box": m}
        if masks is None:
            masks = band_mask(lab)
            if a.mask_out:
                vis = np.zeros(lab.shape[:2] + (3,), np.uint8)
                vis[masks["upper"]] = (200, 200, 200)
                vis[masks["lower"]] = (60, 160, 60)
                Image.fromarray(vis).save(a.mask_out)
        out[p] = {k: stats(lab, m) for k, m in masks.items()}
    if a.photos:
        for name, boxes in PHOTO_BOXES.items():
            im = np.asarray(Image.open(Path(a.photos) / f"{name}.jpg").convert("RGB"))
            lab = srgb_to_lab(im)
            h, w = lab.shape[:2]
            out[name] = {}
            for part, (x0, y0, x1, y1) in boxes.items():
                m = np.zeros((h, w), bool)
                m[int(y0 * h):int(y1 * h), int(x0 * w):int(x1 * w)] = True
                out[name][part] = stats(lab, m)
    print(json.dumps(out, indent=1))


if __name__ == "__main__":
    main()
