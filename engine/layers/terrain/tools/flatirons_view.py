"""Hillshade of a lidar window, north up: flatirons_view.py FILE.tif OUT.jpg WEST SOUTH EAST NORTH STEP [CONTOUR_M]"""
import sys

import numpy as np
from PIL import Image

sys.path.insert(0, __file__.rsplit("/", 1)[0])
import tifffile
import landform_stats as ls


def shade(h, dx, az=315.0, alt=40.0):
    gy, gx = np.gradient(h, dx)
    n = np.sqrt(1 + gx * gx + gy * gy)
    a, b = np.radians(az), np.radians(alt)
    return np.clip((-gx * np.sin(a) * np.cos(b) + gy * np.cos(a) * np.cos(b) + np.sin(b)) / n, 0, 1)


if __name__ == "__main__":
    f, out = sys.argv[1:3]
    w, s, e, n, step = map(float, sys.argv[3:8])
    h, dx, e0, n0 = ls.load(f)
    k = max(int(round(step / dx)), 1)
    a = h[int((n0 - n) / dx):int((n0 - s) / dx), int((w - e0) / dx):int((e - e0) / dx)]
    a = a[:a.shape[0] // k * k, :a.shape[1] // k * k]
    a = a.reshape(a.shape[0] // k, k, a.shape[1] // k, k).mean((1, 3))
    az = float(sys.argv[8]) if len(sys.argv) > 8 else 315.0
    Image.fromarray((np.nan_to_num(shade(a, k * dx, az)) * 255).astype(np.uint8)).save(out, quality=80)
