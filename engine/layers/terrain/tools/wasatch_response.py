"""Screen valley candidates with direct light on fixed survey receivers.

Run from engine with the pipeline Python. The photo and archived image
supply a contrast target only. Compare finalists in apps/stw before adoption.
"""
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image
from scipy.ndimage import binary_erosion, map_coordinates, uniform_filter

from hls_topo import enu, sun_ecef
from resect_photo import rays
from wasatch_valley import P, WINDOWS, bp, oj, relief


def contrast(field, mask):
    # The stored distances are one sample per 4 x 4 pixels. Approximate
    # the 8 to 32 and 16 to 64 pixel bands at that sampling rate.
    mean = field[mask].mean()
    return np.array([(uniform_filter(field, a) - uniform_filter(field, b))[mask].std() / mean
                     for a, b in ((3, 9), (5, 17))])


def reference(file, mask):
    size = mask.shape[::-1]
    with Image.open(file) as image:
        rgb = np.asarray(image.convert("RGB").resize(size, Image.Resampling.BOX)) / 255
    linear = np.where(rgb < 0.04045, rgb/12.92, ((rgb+0.055)/1.055)**2.4)
    return contrast(linear @ [0.2126, 0.7152, 0.0722], mask)


def measure(view):
    name = {"vv014": "olympus", "vv001": "olympus", "vv009": "twin"}[view]
    cfg = json.loads(Path("bench/mountains/views.json").read_text())[view]
    p = cfg["pose"]
    root = bp.STW / "refs" / "pairs" / view
    dist = np.load(root / "depth_m.npy", mmap_mode="r")[::4, ::4]
    mask = np.asarray(Image.open(root / "region.png"))[::4, ::4] > 0
    width, height = cfg["size"]
    y, x = np.mgrid[2:height+2:4, 2:width+2:4]
    focal = height*0.5 / np.tan(np.deg2rad(p["fov_v_deg"]*0.5))
    az, _ = rays(x, y, width, height, focal, p["heading_true"], p["pitch"], p["roll"])
    cx, cy, count = WINDOWS[name]
    i, j = (cx-count//2)*P, (cy-count//2)*P
    lat, lon = bp.cell_latlon(4, 21, cx*P, cy*P)
    heading, _, d = bp.pyproj.Geod(ellps="WGS84").inv(p["lon"], p["lat"], lon, lat)
    basis = oj.axes()*4
    east = dist*np.sin(np.deg2rad(az)) - d*np.sin(np.deg2rad(heading))
    north = dist*np.cos(np.deg2rad(az)) - d*np.cos(np.deg2rad(heading))
    u, v = [a*east + b*north + count*P/2 - 0.5 for a, b in np.linalg.inv(basis)]
    inside = (u >= 60) & (v >= 60) & (u < count*P-60) & (v < count*P-60)
    keep = binary_erosion(mask & inside, structure=np.ones((17, 17)))
    sun = np.array(enu(lat, lon)) @ sun_ecef(np.datetime64(cfg["utc"]))

    def direct_light(z):
        dj, di = np.gradient(z)
        de, dn = [map_coordinates(a*di+b*dj, [v, u], order=1) for a, b in np.linalg.inv(basis.T)]
        mu = (sun[2] - sun[0]*de - sun[1]*dn) / np.sqrt(1 + de*de + dn*dn)
        return contrast(np.maximum(mu, 0), keep)

    h = oj.mosaic(oj.read_patch(bp.STW / "derived/terrain/v4/L21.pages", 21, i//P, j//P, count))
    base = direct_light(h)
    target = reference(root / "photo.jpg", keep) / reference(root / "beauty.png", keep)
    for joints, broad in ((False, False), (True, False), (True, True)):
        delta = relief(h, i, j, 1, joints, broad)
        for strength in (0.3, 0.6, 0.62, 0.64, 0.66, 0.8, 0.9, 1.0, 1.2):
            yield dict(view=view, samples=int(keep.sum()), target=target.tolist(), joints=joints, broad=broad,
                       strength=strength, light_ratio=(direct_light(h + delta*strength)/base).tolist())


if __name__ == "__main__":
    for record in measure(sys.argv[1]):
        print(json.dumps(record), flush=True)
