"""Ridge forcing map for cumulus (ADR 0098): where afternoon thermals rise first.

    python pipeline/clouds/orography.py            writes $STW_DATA/derived/clouds/orography.f16

1024 x 1024 little-endian f16 on an orthographic plane tangent at 40.7 N, 111.5 W (row 0 south,
column 0 west), 1 km per texel: ETOPO 2022 elevation smoothed over 4 km minus the same smoothed over
40 km, in kilometres, faded to zero over the outer 80 km. Heated slopes and crests carry the first
convection of the day (Banta 1990, "The role of mountain flows in making clouds"; Damiani et al.
2008, CuPIDO, BAMS 89, 57), so clouds.density raises the cumulus coverage field by this height."""
import os
import numpy as np
import rasterio
from scipy.ndimage import gaussian_filter, map_coordinates

LAT0, LON0, N, STEP = np.radians(40.7), np.radians(-111.5), 1024, 1000.0
root = os.environ.get("STW_DATA", "/data/stw")
A, E2 = 6378137.0, 0.00669437999014

x = (np.arange(N) + 0.5 - N / 2) * STEP
east, north = np.meshgrid(x, x)
# point on the ellipsoid below each texel: slide along the tangent normal (fixed-point on height)
sl, cl, so, co = np.sin(LAT0), np.cos(LAT0), np.sin(LON0), np.cos(LON0)
U = np.array([cl * co, cl * so, sl]); E = np.array([-so, co, 0.0]); NN = np.array([-sl * co, -sl * so, cl])
nr = A / np.sqrt(1 - E2 * sl * sl)
P0 = np.array([nr * cl * co, nr * cl * so, nr * (1 - E2) * sl])
base = P0 + east[..., None] * E + north[..., None] * NN
t = np.zeros_like(east)
B2 = A * A * (1 - E2)
for _ in range(8):  # Newton on (x^2 + y^2) / a^2 + z^2 / b^2 = 1 along U
    p = base + t[..., None] * U
    f = (p[..., 0] ** 2 + p[..., 1] ** 2) / A**2 + p[..., 2] ** 2 / B2 - 1
    d = 2 * ((p[..., 0] * U[0] + p[..., 1] * U[1]) / A**2 + p[..., 2] * U[2] / B2)
    t -= f / d
p = base + t[..., None] * U
lon = np.degrees(np.arctan2(p[..., 1], p[..., 0]))
lat = np.degrees(np.arctan2(p[..., 2], (1 - E2) * np.hypot(p[..., 0], p[..., 1])))
with rasterio.open(os.path.join(root, "raw/etopo2022/ETOPO_2022_v1_60s_N90W180_surface.tif")) as src:
    z = src.read(1, window=((0, src.height // 2), (0, src.width // 2))).astype(np.float64)
z = map_coordinates(z, [(90 - lat) * 60 - 0.5, (lon + 180) * 60 - 0.5], order=1)
z = np.maximum(z, 0.0)
g = (gaussian_filter(z, 4) - gaussian_filter(z, 40)) / 1000.0
edge = np.minimum.reduce([np.arange(N)[None, :] + 0 * z, np.arange(N)[:, None] + 0 * z])
edge = np.minimum(edge, edge[::-1, ::-1])
g *= np.clip(edge / 80.0, 0, 1)
out = os.path.join(root, "derived/clouds/orography.f16")
g.astype("<f2").tofile(out)
print(out, "km: min %.2f max %.2f mean %.4f sd %.3f" % (g.min(), g.max(), g.mean(), g.std()))
