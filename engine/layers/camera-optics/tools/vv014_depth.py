#!/usr/bin/env python3
"""camera-optics-0012: per-pixel distance and view elevation for the vv014 photo at its solved
pose (manifest solved_*), by ray-marching the 3DEP 1/3 arc-second DEM
($STW_DATA/raw/ecology/3dep13/USGS_13_n41w112.tif, NAVD88 m), curvature included.

    python3 -I vv014_depth.py OUT.npz [--step 8]       # every 8th pixel of 1920 x 1285
"""
import argparse
import math
import os

import numpy as np
from PIL import Image

Image.MAX_IMAGE_PIXELS = None
LAT, LON, GROUND, EYE = 40.684627, -111.79797, 1508.4, 5.0
HEAD, PITCH, ROLL, FOVV = 145.627, 14.637, 1.301, 16.342
W, H = 1920, 1285
R = 6371000.0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--step", type=int, default=8)
    a = ap.parse_args()
    dem_path = os.path.join(os.environ.get("STW_DATA", "/data/stw"), "raw/ecology/3dep13/USGS_13_n41w112.tif")
    im = Image.open(dem_path)
    x0, y0 = im.tag_v2[33922][3], im.tag_v2[33922][4]
    dx = im.tag_v2[33550][0]
    dem = np.asarray(im)
    mlat = 111132.0
    mlon = 111320.0 * math.cos(math.radians(LAT))
    f = (H / 2) / math.tan(math.radians(FOVV / 2))
    rows = np.arange(0, H, a.step)
    cols = np.arange(0, W, a.step)
    cc, rr = np.meshgrid(cols, rows)
    x = (cc + 0.5 - W / 2) / f
    y = (H / 2 - rr - 0.5) / f
    cr, sr = math.cos(math.radians(ROLL)), math.sin(math.radians(ROLL))
    x, y = cr * x + sr * y, -sr * x + cr * y  # roll (clockwise image rotation)
    h, p = math.radians(HEAD), math.radians(PITCH)
    fwd = np.array([math.sin(h) * math.cos(p), math.cos(h) * math.cos(p), math.sin(p)])  # E, N, U
    right = np.array([math.cos(h), -math.sin(h), 0.0])
    up = np.cross(right, fwd)
    d = fwd[None, None] + x[..., None] * right + y[..., None] * up
    d /= np.linalg.norm(d, axis=-1, keepdims=True)
    dist = np.full(x.shape, np.nan)
    hit_h = np.full(x.shape, np.nan)
    z0 = GROUND + EYE
    alive = np.ones(x.shape, bool)
    for s in np.arange(20.0, 15000.0, 5.0):
        e, n, u = d[..., 0] * s, d[..., 1] * s, d[..., 2] * s
        hz = s * np.hypot(d[..., 0], d[..., 1])
        z = z0 + u - hz * hz / (2 * R)
        lat = LAT + n / mlat
        lon = LON + e / mlon
        ci = ((lon - x0) / dx).astype(int)
        ri = ((y0 - lat) / dx).astype(int)
        g = dem[np.clip(ri, 0, dem.shape[0] - 1), np.clip(ci, 0, dem.shape[1] - 1)]
        hit = alive & (z <= g)
        dist[hit] = s
        hit_h[hit] = g[hit]
        alive &= ~hit
        if not alive.any():
            break
    el = np.degrees(np.arcsin(d[..., 2]))
    np.savez_compressed(a.out, rows=rows, cols=cols, dist=dist, hit_h=hit_h, el=el, step=a.step)
    v = dist[np.isfinite(dist)]
    print(f"hits {v.size} of {dist.size}, distance p5/p50/p95 {np.percentile(v, [5, 50, 95]).round(0)}")


if __name__ == "__main__":
    main()
