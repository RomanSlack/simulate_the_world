"""Pose check for bench/mountains: draw the DEM horizon at a view's solved pose over the photo and a render.

A low skyline residual is not proof of a pose: vv009's unconstrained search scored 4.6 px median at an eye
where a foothill 2 km away formed the horizon, and the render showed slopes instead of the far range. This
draws the 5 m lidar DEM horizon (red) and the photo's detected skyline (yellow) on both images so a wrong
pose is visible at a glance.

  python bench/mountains/horizon.py VIEW RENDER.ppm OUT.jpg
Needs pose e, n, z_ground, hag, heading_grid, pitch, focal_px in views.json. Roll is taken as 0, and the
projection uses the small-pitch approximation (good to about a pixel below 10 deg pitch).
"""
import json
import math
import os
import sys
from pathlib import Path

import numpy as np
import rasterio
from PIL import Image, ImageDraw
from rasterio.windows import from_bounds
from scipy import ndimage

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from resect import skyline  # noqa: E402

DATA = Path(os.environ.get("STW_DATA", "/data/stw"))
DEM = DATA / "derived/terrain/t18/truth_dem_5m.tif"


def main():
    view, render, out = sys.argv[1:4]
    V = json.load(open(HERE / "views.json"))[view]
    P = V["pose"]
    W, H = V["size"]
    f, e0, n0 = P["focal_px"], P["e"], P["n"]
    z0, hd, pr = P["z_ground"] + P["hag"], P["heading_grid"], math.radians(P["pitch"])
    m = 31000
    with rasterio.open(DEM) as s:
        w = from_bounds(e0 - m, n0 - m, e0 + m, n0 + m, s.transform).round_offsets().round_lengths()
        z = s.read(1, window=w, boundless=True, fill_value=np.nan).astype(np.float32)
        tr = s.window_transform(w)

    def hgt(e, n):
        return ndimage.map_coordinates(z, [(tr.f - n) / -tr.e - 0.5, (e - tr.c) / tr.a - 0.5], order=1, cval=np.nan)

    cols = np.arange(0, W, 4)
    d = np.concatenate([np.arange(30, 2000, 5.0), np.geomspace(2000, 30000, 1500)])
    rows = []
    for xi in cols - W / 2:
        az = math.radians(hd) + math.atan2(xi, f * math.cos(pr))
        hz = hgt(e0 + d * math.sin(az), n0 + d * math.cos(az))
        el = np.nanmax(np.arctan2(hz - d * d / (2 * 6_371_000.0) - z0, d))
        rows.append(H / 2 - math.hypot(xi, f) * math.tan(el - pr))
    sc0, sc1 = V.get("sky_cols", [0, W])
    _, _, sc, sr, _ = skyline(str(DATA / V["photo"]), sc0, sc1, V.get("sky_max_row", H))
    ims = []
    for path in [DATA / V["photo"], render]:
        im = Image.open(path).convert("RGB").resize((W, H))
        dr = ImageDraw.Draw(im)
        dr.line(list(zip(cols.tolist(), rows)), fill=(255, 0, 0), width=3)
        dr.point(list(zip(sc.tolist(), sr.tolist())), fill=(255, 255, 0))
        ims.append(im.crop((0, 0, W, int(H * 0.45))))
    o = Image.new("RGB", (W, ims[0].height * 2))
    o.paste(ims[0], (0, 0))
    o.paste(ims[1], (0, ims[0].height))
    o.resize((W // 2, o.height // 2)).save(out, quality=88)


if __name__ == "__main__":
    main()
