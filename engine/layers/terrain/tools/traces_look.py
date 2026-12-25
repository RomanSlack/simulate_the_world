"""Trails on real lidar ground: python traces_look.py FILE.tif E N SIZE_M OUT.png [WORKDIR]

Left: hillshade of the lidar at 1 m. Right: the same place, coarse surface (16 m) with the generated
trails (brown where bare). Needs the built traces_look in WORKDIR.
"""
import subprocess
import sys

import numpy as np
from PIL import Image
from scipy import ndimage

sys.path.insert(0, __file__.rsplit("/", 1)[0])
from landform_stats import load

path, e, n, size, out = sys.argv[1], float(sys.argv[2]), float(sys.argv[3]), int(sys.argv[4]), sys.argv[5]
work = sys.argv[6] if len(sys.argv) > 6 else "."
h, dx, x0, y0 = load(path)
half = size // 2 + 1024
c, r = int((e - x0) / dx), int((y0 - n) / dx)
k = round(half / dx)
w = h[r - k:r + k, c - k:c + k]
assert w.shape == (2 * k, 2 * k) and np.isfinite(w).all(), "window leaves the tile or has a hole"
b = round(16 / dx)
g = w[::-1].reshape(2 * k // b, b, 2 * k // b, b).mean((1, 3))
g = ndimage.convolve1d(ndimage.convolve1d(g, [.25, .5, .25], 0), [.25, .5, .25], 1).astype("<f4")
g.tofile(f"{work}/coarse.f32")
print(subprocess.run([f"{work}/traces_look", f"{work}/coarse.f32", str(len(g)), "16", f"{work}/out.f32", str(size)], capture_output=True, text=True, check=True).stdout)
o = np.fromfile(f"{work}/out.f32", "<f4").reshape(2, size, size)[:, ::-1]


def shade(z):
    gy, gx = np.gradient(z)
    l = np.array([-.5, .5, .7])
    return np.clip((-gx * l[0] + gy * l[1] + l[2]) / np.sqrt(1 + gx ** 2 + gy ** 2) / np.linalg.norm(l), 0, 1)


m = round(size / 2 / dx)
real = w[k - m:k + m, k - m:k + m]
real = real.reshape(size, round(1 / dx), size, round(1 / dx)).mean((1, 3))
smooth = ndimage.zoom(g[::-1], 16, order=1, grid_mode=True, mode="nearest")
smooth = ndimage.gaussian_filter(smooth, 8)[1024:1024 + size, 1024:1024 + size]
s = shade(smooth + o[0])[..., None] * np.array([215, 220, 200.])
a = np.clip(o[1] * 2.2, 0, 1)[..., None]
s = s * (1 - a) + a * np.array([120, 70, 30.])
Image.fromarray(np.hstack([np.repeat(shade(real)[..., None], 3, 2) * 235, s]).clip(0, 255).astype(np.uint8)).save(out)
