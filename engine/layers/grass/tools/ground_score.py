#!/usr/bin/env python3
"""Ground-region realism score for grass (evaluation only).

Crops the ground band of standing-eye renders and reference photos into tiles, then reports
per-set colour and texture statistics plus (optionally, via bench/judges/judge.py) set
metrics. Renders: band below the horizon (rows FRAC_R of the frame); photos: bottom band
(rows FRAC_P). Usage:
  ground_score.py tiles --renders DIR --refs DIR --out DIR
  ground_score.py stats --out DIR            (prints JSON: per-set colour/texture stats)
"""
import argparse, glob, json, os
import numpy as np
from PIL import Image

FRAC_R = (0.52, 0.97)  # rendered views at pitch -2..2 with fov_y 40: horizon near 0.45
FRAC_P = (0.55, 0.98)


def tiles(path, frac, n, out, tag):
    im = Image.open(path).convert("RGB")
    w, h = im.size
    y0, y1 = int(frac[0] * h), int(frac[1] * h)
    band_h = y1 - y0
    tw = min(w // n, int(band_h * 1.5))
    xs = np.linspace(0, w - tw, n).astype(int)
    res = []
    for k, x in enumerate(xs):
        t = im.crop((x, y0, x + tw, y0 + int(tw / 1.5)))
        t = t.resize((768, 512), Image.LANCZOS)
        f = os.path.join(out, f"{tag}_{k}.png")
        t.save(f)
        res.append(f)
    return res


def stats(files):
    rows = []
    for f in files:
        a = np.asarray(Image.open(f).convert("RGB"), dtype=np.float32) / 255.0
        lum = a @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)
        s = a.sum(-1) + 1e-4
        r, g = a[..., 0] / s, a[..., 1] / s
        mx, mn = a.max(-1), a.min(-1)
        sat = (mx - mn) / (mx + 1e-4)
        lap = np.abs(4 * lum[1:-1, 1:-1] - lum[:-2, 1:-1] - lum[2:, 1:-1] - lum[1:-1, :-2] - lum[1:-1, 2:])
        rows.append({
            "r_chroma": float(r.mean()), "g_chroma": float(g.mean()),
            "sat_mean": float(sat.mean()),
            "lum_cv": float(lum.std() / (lum.mean() + 1e-4)),
            "texture": float(lap.mean() / (lum.mean() + 1e-4)),
            # bare-soil proxy: low-saturation, locally smooth pixels
            "smooth_frac": float((lap < 0.01 * (lum.mean() + 1e-4) * 4).mean()),
        })
    keys = rows[0].keys()
    return {k: [float(np.mean([r[k] for r in rows])), float(np.std([r[k] for r in rows]))] for k in keys}


def main():
    ap = argparse.ArgumentParser()
    sp = ap.add_subparsers(dest="cmd", required=True)
    t = sp.add_parser("tiles")
    t.add_argument("--renders", required=True)
    t.add_argument("--refs", required=True)
    t.add_argument("--out", required=True)
    t.add_argument("--views", default="stand,south,w1,w2,w3,w4")
    s = sp.add_parser("stats")
    s.add_argument("--out", required=True)
    a = ap.parse_args()
    test, ref = os.path.join(a.out, "test"), os.path.join(a.out, "ref")
    if a.cmd == "tiles":
        os.makedirs(test, exist_ok=True)
        os.makedirs(ref, exist_ok=True)
        for v in a.views.split(","):
            p = os.path.join(a.renders, v + ".png")
            if os.path.exists(p):
                tiles(p, FRAC_R, 3, test, v)
        for p in sorted(glob.glob(os.path.join(a.refs, "*.jpg"))):
            tiles(p, FRAC_P, 2, ref, os.path.splitext(os.path.basename(p))[0])
    else:
        print(json.dumps({"test": stats(sorted(glob.glob(test + "/*.png"))),
                          "ref": stats(sorted(glob.glob(ref + "/*.png")))}, indent=1))


if __name__ == "__main__":
    main()
