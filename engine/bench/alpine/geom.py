"""Per-pixel DEM geometry for a bench/alpine view: ray-cast the 5 m lidar DEM from the solved pose
(same pinhole and roll 0 as the engine's --stand) and write, at 1/4 resolution, distance (m) and the hit's
height (m), plus the DEM skyline row per column. Also draws the DEM skyline over the photo and a render
(the overlay to look at before trusting a pose).

  python bench/alpine/geom.py VIEW [RENDER.ppm] [--sheet out.jpg]
Writes $STW_DATA/derived/bench/alpine/VIEW_geom.npz.
"""
import argparse
import json
import math
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from resect import Dem, R_EARTH  # noqa: E402

DATA = Path("/data/stw")
S = 4  # subsample


def cast(view):
    v = json.load(open(HERE / "views.json"))[view]
    p = v["pose"]; W, H = v["size"]
    e0, n0 = p["e"], p["n"]
    dem = Dem((e0, e0, n0, n0), margin=13000)
    z0 = float(dem.h(np.array([e0]), np.array([n0]))[0]) + p["hag"]
    f = (H / 2) / math.tan(math.radians(p["fov_v_deg"] / 2))
    hd = math.radians(p["heading_grid"] if "heading_grid" in p else p["heading_true"] - p.get("conv", 0.0))
    pt = math.radians(p["pitch"])
    xs = np.arange(S / 2, W, S) - W / 2; ys = H / 2 - np.arange(S / 2, H, S)
    X, Y = np.meshgrid(xs, ys)
    fwd = math.cos(pt) * f - math.sin(pt) * Y; up = math.sin(pt) * f + math.cos(pt) * Y
    az = hd + np.arctan2(X, fwd); el = np.arctan2(up, np.hypot(X, fwd))
    d = np.concatenate([np.arange(2, 300, 1.0), np.arange(300, 2000, 4.0), np.geomspace(2000, 12000, 300)])
    dist = np.full(az.shape, np.inf, np.float32); hz = np.full(az.shape, np.nan, np.float32)
    alive = np.ones(az.shape, bool)
    se, ce, te = np.sin(az), np.cos(az), np.tan(el)
    for di in d:
        z = dem.h(e0 + di * se[alive], n0 + di * ce[alive])
        ray = z0 + di * te[alive] - di * di / (2 * R_EARTH)
        hit = z >= ray
        idx = np.flatnonzero(alive)[hit]
        dist.flat[idx] = di; hz.flat[idx] = z[hit]
        alive.flat[idx] = False
        if not alive.any():
            break
    sky_row = np.array([np.argmax(np.isfinite(dist[:, c])) * S if np.isfinite(dist[:, c]).any() else H for c in range(dist.shape[1])])
    return v, dist, hz, sky_row


def main():
    ap = argparse.ArgumentParser(); ap.add_argument("view"); ap.add_argument("render", nargs="?"); ap.add_argument("--sheet")
    a = ap.parse_args()
    v, dist, hz, sky_row = cast(a.view)
    out = DATA / "derived/bench/alpine"; out.mkdir(parents=True, exist_ok=True)
    np.savez_compressed(out / f"{a.view}_geom.npz", dist=dist, hz=hz, sky_row=sky_row, sub=S)
    if a.sheet:
        ims = [Image.open(DATA / v["photo"]).convert("RGB")]
        if a.render:
            ims.append(Image.open(a.render).convert("RGB"))
        W, H = v["size"]
        sheet = Image.new("RGB", (W * len(ims) // 2, H // 2))
        for k, im in enumerate(ims):
            dr = ImageDraw.Draw(im)
            pts = [(c * S + S / 2, r) for c, r in enumerate(sky_row)]
            dr.line(pts, fill=(255, 0, 255), width=3)
            sheet.paste(im.resize((W // 2, H // 2)), (k * W // 2, 0))
        sheet.save(a.sheet, quality=85)


if __name__ == "__main__":
    main()
