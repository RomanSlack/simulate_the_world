#!/usr/bin/env python3
"""camera-optics-0012: fraction of the view path to vv014's darkest shade that lies in terrain
shadow (sun at the photo's time), from the 3DEP 1/3 arc-second DEM. Uses vv014_depth.npz and
the photo's darkest 1% in the shaded north slope (box rows 50-86%, columns 67-100%).

    python3 -I vv014_path_shadow.py DEPTH.npz
Weights: Rayleigh plus aerosol scattering falls off with height (scale heights 8 km, 1.5 km);
over 2.5 km the extinction weight is within 8%, so samples are weighted by density only.
"""
import math
import os
import sys
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
import vv014_depth as vd  # noqa: E402
import sky_color_lrt as sc  # noqa: E402
from dull_metrics import lab_img, regions  # noqa: E402
from frame_to_radiance import inv_dorf, srgb_to_lin  # noqa: E402

Image.MAX_IMAGE_PIXELS = None


def main():
    z = np.load(sys.argv[1])
    rows, cols, dist = z["rows"], z["cols"], z["dist"]
    img = np.asarray(Image.open(sc.PHOTOS / "vv014.jpg").convert("RGB")).astype(float) / 255
    H, W = img.shape[:2]
    reg = regions(lab_img(srgb_to_lin(img)))
    lin = inv_dorf(np.minimum(img, 0.999))[np.ix_(rows, cols)]
    hit = np.isfinite(dist)
    box = hit.copy()
    box[(rows < int(0.5 * H)) | (rows >= int(0.86 * H)), :] = False
    box[:, cols < int(0.67 * W)] = False
    Y = lin[..., 1]
    m = box & (Y <= np.percentile(Y[box], 1))
    im = Image.open(os.path.join(os.environ.get("STW_DATA", "/data/stw"), "raw/ecology/3dep13/USGS_13_n41w112.tif"))
    x0, y0, dx = im.tag_v2[33922][3], im.tag_v2[33922][4], im.tag_v2[33550][0]
    dem = np.asarray(im)
    mlat, mlon = 111132.0, 111320.0 * math.cos(math.radians(vd.LAT))
    lat0, lon0, _, t, _, _, _, _ = sc.VIEWS["vv014"]
    sel, saz = sc.noaa_sun(t, lat0, lon0)
    sdir = np.array([math.sin(math.radians(saz)) * math.cos(math.radians(sel)), math.cos(math.radians(saz)) * math.cos(math.radians(sel)), math.sin(math.radians(sel))])

    def ground(e, n):
        ci = int((vd.LON + e / mlon - x0) / dx)
        ri = int((y0 - (vd.LAT + n / mlat)) / dx)
        return dem[ri, ci]

    f = (H / 2) / math.tan(math.radians(vd.FOVV / 2))
    h, p = math.radians(vd.HEAD), math.radians(vd.PITCH)
    fwd = np.array([math.sin(h) * math.cos(p), math.cos(h) * math.cos(p), math.sin(p)])
    right = np.array([math.cos(h), -math.sin(h), 0.0])
    up = np.cross(right, fwd)
    cr, sr = math.cos(math.radians(vd.ROLL)), math.sin(math.radians(vd.ROLL))
    fr = []
    surf = []
    for i, j in zip(*np.nonzero(m)):
        x = (cols[j] + 0.5 - W / 2) / f
        y = (H / 2 - rows[i] - 0.5) / f
        x, y = cr * x + sr * y, -sr * x + cr * y
        d = fwd + x * right + y * up
        d /= np.linalg.norm(d)
        L = dist[i, j]
        w_tot = w_sh = 0.0
        for s in np.arange(25.0, L, 50.0):
            pt = np.array([0.0, 0.0, vd.GROUND + vd.EYE]) + d * s
            w = 0.8 * math.exp(-(pt[2] - 1500) / 8000) + 0.2 * math.exp(-(pt[2] - 1500) / 1500)
            lit = True
            for q in np.arange(30.0, 6000.0, 30.0):
                pe = pt + sdir * q
                if pe[2] > 3600:
                    break
                if pe[2] <= ground(pe[0], pe[1]):
                    lit = False
                    break
            w_tot += w
            w_sh += 0 if lit else w
        fr.append(w_sh / w_tot)
        # the target surface itself (2 m above the hit, along the ray back towards the camera)
        pt = np.array([0.0, 0.0, vd.GROUND + vd.EYE]) + d * (L - 10.0)
        surf.append(any(pe[2] <= ground(pe[0], pe[1]) for pe in (pt + sdir * q for q in np.arange(30.0, 6000.0, 30.0)) if pe[2] <= 3600))
    fr = np.array(fr)
    print(f"target surface in cast shadow: {np.mean(surf):.2f} of the darkest pixels")
    print(f"sun el {sel:.1f} az {saz:.1f}; {fr.size} darkest pixels; density-weighted path fraction in terrain shadow: "
          f"p10 {np.percentile(fr, 10):.2f} median {np.median(fr):.2f} p90 {np.percentile(fr, 90):.2f}")


if __name__ == "__main__":
    main()
