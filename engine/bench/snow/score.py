"""Snow scorecard (bench/snow, snow-ice-0002): snow statistics of a live-engine render against
evaluation-only reference photos of the Salt Lake Valley and the Wasatch after fresh snow.

The reference photos are not at the render's pose (bench/references/snow-manifest.json), so the
terms are ratios inside one image that do not depend on exposure, white balance or framing:

  sun_shade    median Y of sunlit snow / median Y of shaded snow (sun-to-sky irradiance ratio
               on snow; clear sky, low sun: about 3 to 10)
  shade_blue   (B/R of shaded snow) / (B/R of sunlit snow): how much bluer the shade is than
               the sunlit snow (camera white balance cancels)
  dark_share   share of region pixels darker than DARK x the sunlit-snow level (forest, rock,
               trunks; snow-loaded trees lower it, wind-scoured rock raises it)
  dark_level   median Y of those dark pixels / sunlit snow
  snow_texture std of log Y inside sunlit snow after a 31 px box high-pass (relief, sastrugi,
               tree wells as seen from afar; a flat white field scores about 0)
  L_median     median CIE L* of the region as displayed (exposure included; fresh snow in a
               photo: about 80 to 95)
  snow_sky     median Y of sunlit snow / median Y of the sky band just above the region
               (exposure-free brightness of snow against the sky; the scene's own meter)

Pixel classes (linear sRGB, Y Rec. 709) inside the image's region polygon (views.json):
  S = p97 of Y in the region (the sunlit-snow level); RGB is divided by the mean colour of the
  pixels above S (the light's colour on snow), then chroma c = (max - min) / max.
  sunlit snow  Y >= SUN x S and c <= CHROMA
  shaded snow  DARK x S <= Y < SUN x S, c <= SHADE_CHROMA and B >= 0.95 R after that division
               (shade is bluer than the lit snow, never redder)
  dark         Y < DARK x S
These thresholds are fixed for every image (no tuning per photo). A sunlit-rock face of
similar brightness counts as snow: the report keeps the class images (--sheet) so that can be
checked by eye.

Usage:
  /data/stw/.venv/bin/python bench/snow/score.py IMAGE_KEY [IMAGE_KEY...] [--sheet out.jpg] [--out scores.json]
  IMAGE_KEY is a key of bench/snow/views.json; renders as KEY@path/to/shot.ppm (the key gives the region).
"""
import argparse
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
SUN, DARK, CHROMA, SHADE_CHROMA = 0.55, 0.12, 0.25, 0.6


def srgb_to_lin(a):
    a = a / 255.0
    return np.where(a <= 0.04045, a / 12.92, ((a + 0.055) / 1.055) ** 2.4)


def load(view):
    p = Path(view["file"])
    if not p.is_absolute():
        p = REPO / p
    im = Image.open(p).convert("RGB")
    if "size" in view:
        im = im.resize(tuple(view["size"]), Image.LANCZOS)
    return np.asarray(im).astype(np.float64)


def poly_mask(shape, polys):
    H, W = shape
    m = Image.new("L", (W, H), 0)
    d = ImageDraw.Draw(m)
    for poly in polys:
        d.polygon([tuple(p) for p in poly], fill=255)
    return np.asarray(m) > 0


def classes(lin, region):
    Y = lin @ np.array([0.2126, 0.7152, 0.0722])
    S = np.percentile(Y[region], 97)
    # White point: the colour of the brightest snow (top 3% of the region), so tinted light
    # (sunrise, alpenglow) does not read as chroma; shaded snow is compared to it.
    top = region & (Y >= S)
    wp = lin[top].mean(0) / max(lin[top].mean(0).mean(), 1e-9)
    rel = lin / wp
    mx, mn = rel.max(-1), rel.min(-1)
    c = (mx - mn) / np.maximum(mx, 1e-6)
    sun = region & (Y >= SUN * S) & (c <= CHROMA)
    shade = region & (Y >= DARK * S) & (Y < SUN * S) & (c <= SHADE_CHROMA) & (rel[..., 2] >= 0.95 * rel[..., 0])
    dark = region & (Y < DARK * S)
    return Y, S, sun, shade, dark


def score(view):
    rgb = load(view)
    lin = srgb_to_lin(rgb)
    H, W = lin.shape[:2]
    region = poly_mask((H, W), [view["region"]]) & ~poly_mask((H, W), view.get("exclude", []))
    Y, S, sun, shade, dark = classes(lin, region)
    br = lambda m: float(np.median(lin[..., 2][m]) / max(np.median(lin[..., 0][m]), 1e-6)) if m.sum() > 50 else float("nan")  # noqa: E731
    out = {"n_region": int(region.sum()), "S_p97": round(float(S), 4),
           "share_sun": round(float(sun.sum() / region.sum()), 4),
           "share_shade": round(float(shade.sum() / region.sum()), 4),
           "dark_share": round(float(dark.sum() / region.sum()), 4)}
    ys, yh = (np.median(Y[m]) if m.sum() > 50 else np.nan for m in (sun, shade))
    out["sun_shade"] = round(float(ys / yh), 3)
    out["shade_blue"] = round(br(shade) / br(sun), 3)
    out["dark_level"] = round(float(np.median(Y[dark]) / ys), 3) if dark.sum() > 50 else None
    lY = np.log(np.maximum(Y, 1e-5))
    hp = lY - ndimage.uniform_filter(lY, 31)
    inner = ndimage.binary_erosion(sun, iterations=3)
    out["snow_texture"] = round(float(hp[inner].std()), 4) if inner.sum() > 200 else None
    # As displayed: median CIE L* of the region (what the viewer sees; exposure included).
    Yr = Y[region]
    out["L_median"] = round(float(np.median(np.where(Yr > 0.008856, 116 * np.cbrt(Yr) - 16, 903.3 * Yr))), 1)
    if "sky" in view:
        sky = poly_mask((H, W), [view["sky"]])
        out["snow_sky"] = round(float(ys / np.median(Y[sky])), 3)
    return out, (rgb, region, sun, shade, dark)


def sheet(rows, path):
    tiles = []
    for key, (rgb, region, sun, shade, dark) in rows:
        H, W = region.shape
        cls = np.zeros((H, W, 3), np.uint8) + 40
        cls[sun] = (255, 250, 230)
        cls[shade] = (90, 130, 230)
        cls[dark] = (150, 60, 30)
        cls[~region] = (rgb[~region] * 0.3).astype(np.uint8)
        pair = np.concatenate([rgb.astype(np.uint8), cls], 1)
        im = Image.fromarray(pair)
        im = im.resize((1600, int(1600 * im.height / im.width)))
        ImageDraw.Draw(im).text((8, 8), key, fill=(255, 0, 0))
        tiles.append(im)
    Wt = 1600
    Ht = sum(t.height for t in tiles)
    out = Image.new("RGB", (Wt, Ht))
    y = 0
    for t in tiles:
        out.paste(t, (0, y))
        y += t.height
    out.save(path, quality=85)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("keys", nargs="+")
    ap.add_argument("--views", default=str(HERE / "views.json"))
    ap.add_argument("--sheet")
    ap.add_argument("--out")
    a = ap.parse_args()
    views = json.loads(Path(a.views).read_text())
    res, rows = {}, []
    for k in a.keys:
        name, _, path = k.partition("@")
        view = dict(views[name])
        if path:
            view["file"] = path
        s, r = score(view)
        res[k] = s
        rows.append((k, r))
    cols = ["L_median", "sun_shade", "shade_blue", "dark_share", "dark_level", "snow_texture", "snow_sky", "share_sun", "share_shade"]
    print(f"{'image':28s} " + " ".join(f"{c:>12s}" for c in cols))
    for k, s in res.items():
        print(f"{k:28s} " + " ".join(f"{s.get(c) if s.get(c) is not None else float('nan'):12.3f}" for c in cols))
    if a.out:
        Path(a.out).parent.mkdir(parents=True, exist_ok=True)
        Path(a.out).write_text(json.dumps(res, indent=1))
    if a.sheet:
        Path(a.sheet).parent.mkdir(parents=True, exist_ok=True)
        sheet(rows, a.sheet)


if __name__ == "__main__":
    sys.exit(main())
