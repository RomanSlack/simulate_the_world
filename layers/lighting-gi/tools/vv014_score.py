"""vv014 scorecard (valley-view-0003 streams 3 and 5: rock and lighting).

Scores live-engine renders of the vv014 view (apps/stw, fov 16.2, 1920x1285) against the
photo $STW_DATA/refs/valley-view/photos/vv014.jpg. Until terrain-0018 solves the pose the
two images are not pixel aligned, so every score here is alignment free: each image is
segmented by its own colours, and only statistics are compared. With a solved pose,
`--aligned` adds the shadow-mask IoU (same pixels).

Same definitions as terrain-0018's mountain_scorecard.py where they overlap (shading
p95/p5 of linear luminance, dark fraction under half the median, DoG relief bands), so the
numbers can be read side by side.

Regions (per image, from CIELAB of the displayed pixels):
  sky     above the skyline (per column, the first row from the top that is not blue sky)
  terrain below the skyline, above the bottom 7% (houses in the photo)
  shade   terrain with linear luminance under half the terrain median
  rock    lit terrain, L* >= 50 and chroma <= 22 and a* > -4 (pale, unsaturated, not green)
  green   lit terrain, a* <= -6 (green), or L* < 40 with a* <= -2 (green chroma, not tree
          cover: bare grass scores as green too; tree cover is scored by hand on crops)
  other   the rest of lit terrain (tan grass, mixed)

Usage:
  python3 -I vv014_score.py RENDER.ppm [RENDER2.ppm ...] [--names a,b] [--aligned] [--out scores.json]
"""

import argparse
import json
import os
import sys
from pathlib import Path

import numpy as np
from PIL import Image
from scipy import ndimage

PHOTO = Path(os.environ.get("STW_DATA", "/data/stw")) / "refs/valley-view/photos/vv014.jpg"


def srgb_to_linear(c):
    c = c / 255.0
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def lab(rgb8):
    lin = srgb_to_linear(rgb8.astype(np.float64))
    m = np.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]])
    xyz = lin @ m.T / np.array([0.95047, 1.0, 1.08883])
    f = np.where(xyz > 216 / 24389, np.cbrt(xyz), (24389 / 27 * xyz + 16) / 116)
    L = 116 * f[..., 1] - 16
    a = 500 * (f[..., 0] - f[..., 1])
    b = 200 * (f[..., 1] - f[..., 2])
    return np.stack([L, a, b], -1), lin @ np.array([0.2126, 0.7152, 0.0722])


def segment(rgb8):
    labi, Y = lab(rgb8)
    H, W = Y.shape
    L, a, b = labi[..., 0], labi[..., 1], labi[..., 2]
    skyish = (b < -15) & (L > 35) & (a > -12)
    # skyline: first row from the top where a 5-px vertical run is not sky
    notsky = ~skyish
    run = ndimage.uniform_filter1d(notsky.astype(np.float32), 5, axis=0, origin=-2) > 0.99
    first = np.where(run.any(0), run.argmax(0), H)
    rows = np.arange(H)[:, None]
    sky = rows < first[None, :]
    terrain = (~sky) & (rows < int(H * 0.93))
    med = np.median(Y[terrain])
    shade = terrain & (Y < 0.5 * med)
    lit = terrain & ~shade
    C = np.hypot(a, b)
    rock = lit & (L >= 50) & (C <= 22) & (a > -4)
    green = lit & ~rock & ((a <= -6) | ((L < 40) & (a <= -2)))
    other = lit & ~rock & ~green
    return dict(sky=sky, terrain=terrain, shade=shade, rock=rock, green=green, other=other), labi, Y, first


def crop_ratio(Y, t):
    H, W = Y.shape
    c = (slice(H // 3, 2 * H // 3), slice(W // 3, 2 * W // 3))
    y = Y[c][t[c]]
    if y.size < 100:
        return float("nan")
    p5, p95 = np.percentile(y, [5, 95])
    return float(p95 / max(p5, 1e-9))


def relief(Y, mask):
    """std of DoG bands (1-2, 2-4, 4-8 px) of linear luminance over the mean, on mask."""
    out = []
    g = [ndimage.gaussian_filter(Y, s) for s in (1, 2, 4, 8)]
    for i in range(3):
        d = (g[i] - g[i + 1])[mask]
        out.append(float(d.std() / max(Y[mask].mean(), 1e-9)))
    return out


def score(path):
    rgb = np.asarray(Image.open(path).convert("RGB"))
    seg, labi, Y, sky_row = segment(rgb)
    t = seg["terrain"]
    yt = Y[t]
    p5, p50, p95 = np.percentile(yt, [5, 50, 95])
    s = {
        "size": list(rgb.shape[:2]),
        "skyline_row_median": float(np.median(sky_row)),
        "shading_p95_p5": float(p95 / max(p5, 1e-9)),
        "shading_p95_p50": float(p95 / max(p50, 1e-9)),
        "dark_fraction": float(seg["shade"].sum() / t.sum()),
        # central third (a 3x crop), the region terrain-0018's scorecard scores
        "shading_p95_p5_crop3": crop_ratio(Y, t),
        "relief_dog_1_2_4_8": relief(Y, t),
        "regions": {},
    }
    for k in ("sky", "terrain", "shade", "rock", "green", "other"):
        m = seg[k]
        n = int(m.sum())
        r = {"fraction_of_terrain" if k != "sky" else "fraction_of_frame": float(n / (t.sum() if k != "sky" else m.size))}
        if n:
            v = labi[m]
            r["lab_mean"] = [round(float(x), 2) for x in v.mean(0)]
            r["lab_std"] = [round(float(x), 2) for x in v.std(0)]
        s["regions"][k] = r
    return s, seg


def de(a, b):
    return float(np.linalg.norm(np.array(a) - np.array(b)))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("renders", nargs="+")
    ap.add_argument("--names")
    ap.add_argument("--aligned", action="store_true", help="pose solved: add shadow IoU")
    ap.add_argument("--out")
    ap.add_argument("--masks", help="write a mask preview PNG per image into this dir")
    a = ap.parse_args()
    names = a.names.split(",") if a.names else [Path(p).parent.name for p in a.renders]
    photo, pseg = score(PHOTO)
    res = {"photo": photo}
    for n, p in zip(names, a.renders):
        s, seg = score(p)
        d = {}
        for k in ("rock", "green", "shade", "sky", "terrain"):
            if "lab_mean" in s["regions"][k] and "lab_mean" in photo["regions"][k]:
                d[k] = round(de(s["regions"][k]["lab_mean"], photo["regions"][k]["lab_mean"]), 2)
        s["dE_vs_photo"] = d
        if a.aligned:
            inter = (seg["shade"] & pseg["shade"]).sum()
            uni = (seg["shade"] | pseg["shade"]).sum()
            s["shadow_iou"] = float(inter / max(uni, 1))
        res[n] = s
        if a.masks:
            Path(a.masks).mkdir(parents=True, exist_ok=True)
            write_mask(seg, Path(a.masks) / f"{n}-mask.png")
    if a.masks:
        write_mask(pseg, Path(a.masks) / "photo-mask.png")
    txt = json.dumps(res, indent=1)
    if a.out:
        Path(a.out).write_text(txt)
    # compact table
    keys = ["photo"] + names
    print(f"{'run':14s} {'p95/p5':>7s} {'crop3':>6s} {'dark':>6s} {'rock%':>6s} {'green%':>7s} {'shade%':>6s}  rock Lab            green Lab           shade Lab")
    for k in keys:
        s = res[k]
        r = s["regions"]
        f = lambda q: " ".join(f"{x:6.1f}" for x in r[q].get("lab_mean", [np.nan] * 3))
        print(
            f"{k:14s} {s['shading_p95_p5']:7.2f} {s['shading_p95_p5_crop3']:6.2f} {s['dark_fraction']:6.3f} {r['rock']['fraction_of_terrain'] * 100:6.1f} "
            f"{r['green']['fraction_of_terrain'] * 100:7.1f} {r['shade']['fraction_of_terrain'] * 100:6.1f}  {f('rock')}  {f('green')}  {f('shade')}"
        )


def write_mask(seg, path):
    H, W = seg["sky"].shape
    img = np.zeros((H, W, 3), np.uint8)
    img[seg["sky"]] = (90, 140, 230)
    img[seg["rock"]] = (225, 215, 195)
    img[seg["green"]] = (40, 120, 40)
    img[seg["other"]] = (170, 150, 90)
    img[seg["shade"]] = (25, 25, 60)
    Image.fromarray(img).resize((W // 2, H // 2)).save(path)


if __name__ == "__main__":
    sys.exit(main())
