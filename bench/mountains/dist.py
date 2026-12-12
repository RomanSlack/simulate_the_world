"""Distance (m) to the terrain per pixel of a solved view (bench/mountains), for the haze-vs-distance score.
Ray-casts the 5 m lidar DEM (terrain-0018's truth_dem_5m.tif) from the pose in views.json (same pinhole as
resect_photo.rays, Earth curvature d^2 / 2R), every 4th pixel, upsampled nearest; NaN where no hit within
40 km. Writes $STW_DATA/derived/bench/mountains/VIEW_dist.npy (float32, photo size) and VIEW_normal.npy
(float16, photo size x 3: the DEM's unit normal at the hit, east / north / up, 5 m cells; 0 where no hit).
  /data/stw/.venv/bin/python bench/mountains/dist.py VIEW"""
import json
import math
import sys
from pathlib import Path

import numpy as np
from PIL import Image

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / "layers/terrain/tools"))
from resect_photo import Dem, rays, R_EARTH  # noqa: E402

DATA = Path("/data/stw")
v = sys.argv[1]
V = json.loads((HERE / "views.json").read_text())[v]
P = V["pose"]
W, H = Image.open(DATA / V["photo"]).size
S = 4
cols, rows = np.meshgrid(np.arange(S / 2, S * math.ceil(W / S), S), np.arange(S / 2, S * math.ceil(H / S), S))  # covers sizes not divisible by S
if "e" not in P:  # a pose given as lat, lon, true heading and vertical fov (vv014)
    from pyproj import Proj, Transformer
    P["e"], P["n"] = Transformer.from_crs("EPSG:4326", "EPSG:26912", always_xy=True).transform(P["lon"], P["lat"])
    P["heading_grid"] = P["heading_true"] - Proj("EPSG:26912").get_factors(P["lon"], P["lat"]).meridian_convergence
    P["focal_px"] = (H / 2) / math.tan(math.radians(P["fov_v_deg"] / 2))
e0, n0 = P["e"], P["n"]
R = 30_000.0  # the DEM window must not cross its top or left edge (rasterio clips and shifts it)
dem = Dem(str(DATA / "derived/terrain/t18/truth_dem_5m.tif"), (e0 - R, e0 + R, n0 - R, n0 + R))
z0 = float(P.get("z_ground", dem.height(np.array([e0]), np.array([n0]))[0])) + P["hag"]
az, el = rays(cols.ravel(), rows.ravel(), W, H, P["focal_px"], P["heading_grid"], P["pitch"], P["roll"])
dist = np.full(az.shape, np.nan)
he = np.full(az.shape, np.nan); hn = np.full(az.shape, np.nan)
alive = np.ones(az.shape, bool)
sa, ca, te = np.sin(np.radians(az)), np.cos(np.radians(az)), np.tan(np.radians(el))
d = 20.0
while d < R and alive.any():
    i = np.nonzero(alive)[0]
    z = dem.height(e0 + d * sa[i], n0 + d * ca[i])
    hit = np.isfinite(z) & (z0 + d * te[i] - d * d / (2 * R_EARTH) <= z)
    dist[i[hit]] = d; alive[i[hit]] = False
    he[i[hit]] = e0 + d * sa[i[hit]]; hn[i[hit]] = n0 + d * ca[i[hit]]
    d += max(5.0, d * 0.004)
from scipy import ndimage  # noqa: E402
gy, gx = np.gradient(dem.z, dem.res)  # rows run south: d/dnorth = -gy
ok = np.isfinite(he)
rr = (dem.tr.f - hn[ok]) / -dem.tr.e - 0.5; cc = (he[ok] - dem.tr.c) / dem.tr.a - 0.5
nx = -ndimage.map_coordinates(gx, [rr, cc], order=1); ny = ndimage.map_coordinates(gy, [rr, cc], order=1)
nv = np.stack([nx, ny, np.ones_like(nx)], 1); nv /= np.linalg.norm(nv, axis=1, keepdims=True)
N = np.zeros((az.size, 3)); N[ok] = nv
nimg = np.repeat(np.repeat(N.reshape(cols.shape + (3,)), S, 0), S, 1)[:H, :W].astype(np.float16)
out = np.repeat(np.repeat(dist.reshape(cols.shape), S, 0), S, 1)[:H, :W].astype(np.float32)
o = DATA / "derived/bench/mountains"; o.mkdir(parents=True, exist_ok=True)
np.save(o / f"{v}_dist.npy", out)
np.save(o / f"{v}_normal.npy", nimg)
print(v, "hit share", np.isfinite(out).mean().round(3), "km p5/p50/p95", np.nanpercentile(out, [5, 50, 95]).round(-1) / 1000)
