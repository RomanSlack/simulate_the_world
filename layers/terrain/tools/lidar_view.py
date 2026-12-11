"""Honesty check for terrain renders: draw the RAW lidar (USGS 3DEP 1 m, not our
pages) from exactly the camera of an engine render, with the same shading model,
and put the two side by side.

The lidar path shares no code with the engine: posts are taken from the source
GeoTIFFs, converted with PROJ (NAVD88 + project geoid -> NAD83(2011) ellipsoidal ->
ITRF2014 at 2020.0, then ECEF), projected with a z-buffered point splat in numpy.
Areas outside the two lidar tiles (x43y450, x44y450) stay black in the lidar half.

Usage: /data/stw/.venv/bin/python -I lidar_view.py RENDER.json OUT.jpg [--step M] [--label TEXT]
"""
import argparse
import json
import os
from pathlib import Path

import numpy as np
import pyproj
import rasterio
from PIL import Image, ImageDraw
from pyproj import Transformer

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
RAW = STW / "raw"
pyproj.network.set_network_enabled(False)
pyproj.datadir.append_data_dir(str(STW / "proj"))
TILES = [  # path, geoid, column offset (1 m posts) in the 20 x 10 km mosaic
    (RAW / "usgs_3dep_1m/USGS_1M_12_x43y450_UT_StatewideNCentral_2020_A20.tif", "us_noaa_g2012bu0.tif", 0),
    (RAW / "usgs_3dep_1m/USGS_1M_12_x44y450_UT_StatewideNCentral_2020_A20.tif", "us_noaa_g2012bu0.tif", 10000),
    (RAW / "usgs_3dep_1m/USGS_1M_12_x43y450_UT_2023SaltLakeCo_C24.tif", "us_noaa_g2018u0.tif", 0),
]


def geoid_n(grid, lon, lat):
    t = Transformer.from_pipeline(
        "+proj=pipeline +step +proj=unitconvert +xy_in=deg +xy_out=rad "
        f"+step +proj=vgridshift +grids={grid} +multiplier=1 "
        "+step +proj=unitconvert +xy_in=rad +xy_out=deg")
    return t.transform(lon, lat, np.zeros_like(lon))[2]


def mosaic(step, box=None):
    W, H = 20012, 10012
    z = np.full((H, W), np.nan, np.float32)
    for path, grid, coff in TILES:
        with rasterio.open(path) as src:
            a = src.read(1)
        utm_to_nad = Transformer.from_crs("EPSG:6341", "EPSG:6318", always_xy=True)
        e = 429994.5 + coff + np.arange(0, a.shape[1], 50)
        n = 4500005.5 - np.arange(0, a.shape[0], 50)
        E, N = np.meshgrid(e, n)
        lo, la = utm_to_nad.transform(E, N)
        g = geoid_n(grid, lo.ravel(), la.ravel()).reshape(E.shape)
        from scipy import ndimage
        rr, cc = np.mgrid[0:a.shape[0], 0:a.shape[1]].astype(np.float32)
        G = ndimage.map_coordinates(g, [rr / 50.0, cc / 50.0], order=1, mode="nearest").astype(np.float32)
        sl = (slice(0, a.shape[0]), slice(coff, coff + a.shape[1]))
        take = (a > -1e4) & ~np.isfinite(z[sl])
        z[sl][take] = a[take] + G[take]
    E = 429994.5 + np.arange(z.shape[1])
    N = 4500005.5 - np.arange(z.shape[0])
    if box is not None:  # (e_min, e_max, n_min, n_max): only posts near the camera
        cs = (E >= box[0]) & (E <= box[1])
        rs = (N >= box[2]) & (N <= box[3])
        z, E, N = z[np.ix_(rs, cs)], E[cs], N[rs]
    return z[::step, ::step], E[::step], N[::step]


def quat_to_mat(x, y, zq, w):
    return np.array([
        [1 - 2 * (y * y + zq * zq), 2 * (x * y - zq * w), 2 * (x * zq + y * w)],
        [2 * (x * y + zq * w), 1 - 2 * (x * x + zq * zq), 2 * (y * zq - x * w)],
        [2 * (x * zq - y * w), 2 * (y * zq + x * w), 1 - 2 * (x * x + y * y)],
    ])


def render(meta, step, radius=None):
    W, H = meta["width"], meta["height"]
    cam = meta["camera"]
    eye = np.array(cam["eye_ecef"])
    R = quat_to_mat(*cam["rot_xyzw"])  # camera axes -> ECEF; camera looks along -Z
    f = (H * 0.5) / np.tan(cam["fov_y_rad"] * 0.5)
    box = None
    if radius:
        ee, nn = Transformer.from_crs("EPSG:6318", "EPSG:6341", always_xy=True).transform(cam["eye"][1], cam["eye"][0])
        box = (ee - radius, ee + radius, nn - radius, nn + radius)
    z, E, N = mosaic(step, box)
    # shading normals from the DEM (ENU; grid convergence 0.46 deg ignored)
    dzdy, dzdx = np.gradient(z, -step, step)
    nE, nN, nU = -dzdx, -dzdy, np.ones_like(z)
    inv = 1.0 / np.sqrt(nE * nE + nN * nN + 1.0)
    Eg, Ng = np.meshgrid(E, N)
    ok = np.isfinite(z) & np.isfinite(nE)
    Eg, Ng, zz = Eg[ok], Ng[ok], z[ok].astype(np.float64)
    nE, nN, nU = (nE * inv)[ok], (nN * inv)[ok], (nU * inv)[ok]
    utm_to_nad = Transformer.from_crs("EPSG:6341", "EPSG:6318", always_xy=True)
    nad_to_itrf = Transformer.from_crs("EPSG:6319", "EPSG:7912", always_xy=True, only_best=True)
    lo, la = utm_to_nad.transform(Eg, Ng)
    lo2, la2, h2, _ = nad_to_itrf.transform(lo, la, zz, np.full(zz.shape, 2020.0))
    ecef = Transformer.from_crs("EPSG:7912", "EPSG:7789", always_xy=True)  # ITRF2014 geographic -> geocentric
    X, Y, Z = ecef.transform(lo2, la2, h2)
    P = np.stack([X - eye[0], Y - eye[1], Z - eye[2]], axis=1)
    pc = P @ R  # camera coordinates
    depth = -pc[:, 2]
    vis = depth > 1.0
    px = W * 0.5 + f * pc[:, 0] / np.where(vis, depth, 1)
    py = H * 0.5 - f * pc[:, 1] / np.where(vis, depth, 1)
    # ENU -> ECEF for normals at the site
    lat0, lon0 = np.radians(np.mean(la2)), np.radians(np.mean(lo2))
    e_ = np.array([-np.sin(lon0), np.cos(lon0), 0.0])
    n_ = np.array([-np.sin(lat0) * np.cos(lon0), -np.sin(lat0) * np.sin(lon0), np.cos(lat0)])
    u_ = np.array([np.cos(lat0) * np.cos(lon0), np.cos(lat0) * np.sin(lon0), np.sin(lat0)])
    nrm = np.outer(nE, e_) + np.outer(nN, n_) + np.outer(nU, u_)
    sun = np.array(meta["sun_ecef"])
    sun = sun / np.linalg.norm(sun)
    ndl = np.clip(nrm @ sun, 0, None)
    slope = 1.0 - nU
    t = np.clip((slope - 0.12) / (0.45 - 0.12), 0, 1)
    t = t * t * (3 - 2 * t)
    alb = np.outer(1 - t, [0.30, 0.27, 0.20]) + np.outer(t, [0.30, 0.30, 0.29])
    sky = np.array(meta["sky"])
    lit = alb * (meta["sun_intensity"] * np.array([1.0, 0.96, 0.90]) * ndl[:, None] + meta["ambient"] * sky * (0.6 + 0.4 * nU)[:, None])
    # haze as in the engine (sigma0 from the view, exponential atmosphere, H = 8 km)
    sigma0 = meta.get("haze_sigma0", 1.0 / 60000.0)
    d = np.linalg.norm(P, axis=1)
    hc = cam["eye"][2] + 16.0  # orthometric camera height (N about -16 m here)
    hp = h2 + 16.0
    dh = hc - hp
    Hs = 8000.0
    col = np.where(np.abs(dh) > 1.0, Hs * (np.exp(-np.minimum(hp, hc) / Hs) - np.exp(-np.maximum(hp, hc) / Hs)) / np.maximum(np.abs(dh), 1e-9), np.exp(-hc / Hs))
    k = np.exp(-sigma0 * d * col)
    rgb = lit * k[:, None] + sky[None, :] * (1 - k[:, None])
    # splat: radius from post spacing, nearest wins
    rad = np.clip(np.ceil(step * f / np.maximum(depth, 1e-3) * 0.75), 1, 6).astype(int)
    keep = vis & (px > -8) & (px < W + 8) & (py > -8) & (py < H + 8)
    px, py, depth, rgb, rad = px[keep], py[keep], depth[keep], rgb[keep], rad[keep]
    zbuf = np.full(H * W, np.inf)
    img = np.zeros((H * W, 3))
    for r in range(1, 7):
        sel = rad == r
        if not sel.any():
            continue
        offs = [(dx, dy) for dx in range(-(r // 2), r - r // 2) for dy in range(-(r // 2), r - r // 2)]
        for dx, dy in offs:
            x = (px[sel] + dx).astype(int)
            y = (py[sel] + dy).astype(int)
            m = (x >= 0) & (x < W) & (y >= 0) & (y < H)
            idx = y[m] * W + x[m]
            dd = depth[sel][m]
            order = np.lexsort((dd, idx))
            idx, dd, cc = idx[order], dd[order], rgb[sel][m][order]
            first = np.r_[True, idx[1:] != idx[:-1]]
            idx, dd, cc = idx[first], dd[first], cc[first]
            better = dd < zbuf[idx]
            zbuf[idx[better]] = dd[better]
            img[idx[better]] = cc[better]
    img = img.reshape(H, W, 3)
    srgb = np.where(img <= 0.0031308, 12.92 * img, 1.055 * np.power(np.clip(img, 0, None), 1 / 2.4) - 0.055)
    return (np.clip(srgb, 0, 1) * 255 + 0.5).astype(np.uint8)


def read_ppm(path):
    with open(path, "rb") as f:
        data = f.read()
    parts = data.split(b"\n", 3)
    w, h = map(int, parts[1].split())
    return np.frombuffer(parts[3], np.uint8).reshape(h, w, 3)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("render_json")
    ap.add_argument("out")
    ap.add_argument("--step", type=int, default=2)
    ap.add_argument("--label", default="")
    ap.add_argument("--half-width", type=int, default=960)
    ap.add_argument("--radius", type=float, default=None, help="only lidar posts within this UTM box half-size (m) of the eye")
    a = ap.parse_args()
    meta = json.loads(Path(a.render_json).read_text())
    engine = read_ppm(Path(a.render_json).with_suffix(".ppm"))
    lidar = render(meta, a.step, a.radius)
    hw = a.half_width
    hh = int(round(hw * meta["height"] / meta["width"]))
    left = Image.fromarray(engine).resize((hw, hh), Image.LANCZOS)
    right = Image.fromarray(lidar).resize((hw, hh), Image.LANCZOS)
    sheet = Image.new("RGB", (2 * hw + 8, hh + 26), (255, 255, 255))
    sheet.paste(left, (0, 26))
    sheet.paste(right, (hw + 8, 26))
    d = ImageDraw.Draw(sheet)
    d.text((6, 6), f"stw-terrain engine: {a.label}", fill=(0, 0, 0))
    d.text((hw + 14, 6), f"raw USGS 3DEP 1 m lidar, same camera, independent point-splat renderer (step {a.step} m" + (f", within {a.radius / 1000:.0f} km)" if a.radius else ")"), fill=(0, 0, 0))
    sheet.save(a.out, quality=88)
    np.save(Path(a.out).with_suffix(".lidar.npy"), lidar)
    print(a.out)


if __name__ == "__main__":
    main()
