"""geology-0014 step 1: does the lidar relief reach the screen? Band-by-band comparison of the engine's
shading normals (terrain-normals dump) against the 1 m 3DEP DTM ray-cast at the same camera.

For a terrain-normals dump (FILE.f32 + FILE.json: eye, target, vertical fov, size; ECEF normals), this
ray-casts the 1 m DTM mosaic (raw/usgs_3dep_1m, v4's priority order) from the same eye, takes the DTM
normal at each hit prefiltered to the pixel footprint, and Lambert-shades both normal images under one
light (default az 250, el 30, as terrain-0026's zoom metric). Reported per DoG band of the shade
(sigma 0.5-1, 1-2, 2-4, 4-8, 8-16 px) on steep (> 30 deg DTM slope) mountain pixels (2 to 30 km):
  ratio   std(engine band) / std(DTM band): share of the data's relief power on screen
  corr    correlation of the two bands (registration limits it at the finest bands)
Several dumps of the same camera can be given (e.g. tiles on and off).

  python layers/geology/tools/relief_budget.py OUT.json DUMP.f32 [DUMP2.f32 ...] [--light AZ,EL]
"""
import json
import math
import sys
from pathlib import Path

import numpy as np
import rasterio
from rasterio.merge import merge
from rasterio.windows import from_bounds
from scipy import ndimage
from pyproj import Transformer

R_EARTH = 6_371_000.0
DATA = Path("/data/stw")
# v4 priority: first listed wins (layers/terrain/README.md, pages v4)
TILES = ["USGS_1M_12_x43y450_UT_StatewideNCentral_2020_A20.tif", "USGS_1M_12_x44y450_UT_StatewideNCentral_2020_A20.tif",
         "USGS_1M_12_x43y451_UT_2023SaltLakeCo_C24.tif", "USGS_1M_12_x42y451_UT_2023SaltLakeCo_C24.tif",
         "USGS_1M_12_x43y450_UT_2023SaltLakeCo_C24.tif"]


class Grid:
    def __init__(self, z, tr):
        self.z, self.tr = z, tr

    def at(self, img, e, n, order=1):
        r = (self.tr.f - n) / -self.tr.e - 0.5
        c = (e - self.tr.c) / self.tr.a - 0.5
        return ndimage.map_coordinates(img, [r, c], order=order, cval=np.nan)


def load_box(path, box):
    with rasterio.open(path) as s:
        w = from_bounds(box[0], box[2], box[1], box[3], s.transform).round_offsets().round_lengths()
        z = s.read(1, window=w, boundless=True, fill_value=np.nan).astype(np.float32)
        z[(z < -1000) | (z > 9000)] = np.nan
        return Grid(z, s.window_transform(w))


def dtm_1m(box):
    srcs = [rasterio.open(DATA / "raw/usgs_3dep_1m" / t) for t in TILES]
    z, tr = merge(srcs, bounds=(box[0], box[2], box[1], box[3]), res=1.0, nodata=np.nan, dtype="float32")
    for s in srcs:
        s.close()
    z = z[0]
    z[(z < -1000) | (z > 9000)] = np.nan
    return Grid(z, tr)


def camera(meta):
    fwd = Transformer.from_crs("EPSG:4326", "EPSG:26912", always_xy=True)
    W, H = meta["width"], meta["height"]
    (la, lo, agl), (tla, tlo, tagl) = meta["eye"], meta["target"]
    e0, n0 = fwd.transform(lo, la)
    et, nt = fwd.transform(tlo, tla)
    c5 = load_box(DATA / "derived/terrain/t18/truth_dem_5m.tif", (min(e0, et) - 2000, max(e0, et) + 2000, min(n0, nt) - 2000, max(n0, nt) + 2000))
    z0 = float(c5.at(c5.z, np.array([e0]), np.array([n0]))[0]) + agl
    d = math.hypot(et - e0, nt - n0)
    zt = float(c5.at(c5.z, np.array([et]), np.array([nt]))[0]) + tagl - d * d / (2 * R_EARTH)
    f = np.array([et - e0, nt - n0, zt - z0]); f /= np.linalg.norm(f)
    r = np.cross(f, [0, 0, 1.0]); r /= np.linalg.norm(r)
    u = np.cross(r, f)
    F = (H / 2) / math.tan(math.radians(meta["fov_deg"]) / 2)
    return np.array([e0, n0, z0]), f, r, u, F, W, H


def dirs(cam, cols, rows):
    E, f, r, u, F, W, H = cam
    d = f[None] * F + r[None] * (cols - W / 2)[:, None] + u[None] * (H / 2 - rows)[:, None]
    return d / np.linalg.norm(d, axis=1, keepdims=True)


def raycast(cam, grid5, grid1, rmax=30_000.0):
    E, f, r, u, F, W, H = cam
    S = 4
    cc, rr = np.meshgrid(np.arange(S / 2, W, S), np.arange(S / 2, H, S))
    D = dirs(cam, cc.ravel(), rr.ravel())
    t = np.full(len(D), np.nan)
    alive = np.ones(len(D), bool)
    s = 20.0
    while s < rmax and alive.any():
        i = np.nonzero(alive)[0]
        p = E[None] + s * D[i]
        g = grid5.at(grid5.z, p[:, 0], p[:, 1]) - ((p[:, 0] - E[0]) ** 2 + (p[:, 1] - E[1]) ** 2) / (2 * R_EARTH)
        hit = np.isfinite(g) & (p[:, 2] <= g)
        t[i[hit]] = s; alive[i[hit]] = False
        s += max(4.0, s * 0.002)
    tc = t.reshape(cc.shape)
    # every pixel: start just before the nearest coarse hit around it, refine on the 1 m DTM
    tmin = ndimage.minimum_filter(np.where(np.isfinite(tc), tc, 1e9), size=3)
    t0 = np.repeat(np.repeat(tmin, S, 0), S, 1)
    t0 = np.pad(t0, ((0, max(0, H - t0.shape[0])), (0, max(0, W - t0.shape[1]))), mode="edge")[:H, :W]
    out = np.full((H, W), np.nan, np.float32)
    cols, rows = np.meshgrid(np.arange(W) + 0.5, np.arange(H) + 0.5)
    span = np.arange(-40.0, 40.0, 1.0)
    for y0 in range(0, H, 64):
        sl = slice(y0, min(y0 + 64, H))
        tt = t0[sl].ravel()
        ok = tt < 1e8
        if not ok.any():
            continue
        Dc = dirs(cam, cols[sl].ravel()[ok], rows[sl].ravel()[ok])
        ts = tt[ok][:, None] + span[None] * np.maximum(1.0, tt[ok][:, None] / 4000.0)
        p = E[None, None] + ts[..., None] * Dc[:, None]
        g = grid1.at(grid1.z, p[..., 0].ravel(), p[..., 1].ravel()).reshape(ts.shape)
        g -= ((p[..., 0] - E[0]) ** 2 + (p[..., 1] - E[1]) ** 2) / (2 * R_EARTH)
        above = p[..., 2] - g
        below = np.isfinite(above) & (above <= 0)
        k = below.argmax(1)
        has = below.any(1) & (k > 0)
        kk = np.maximum(k, 1)
        a0 = above[np.arange(len(k)), kk - 1]; a1 = above[np.arange(len(k)), kk]
        w = np.clip(a0 / np.maximum(a0 - a1, 1e-6), 0, 1)
        th = ts[np.arange(len(k)), kk - 1] * (1 - w) + ts[np.arange(len(k)), kk] * w
        th[~has] = np.nan
        blk = np.full(tt.shape, np.nan, np.float32); blk[ok] = th
        out[sl] = blk.reshape(-1, W)
    return out


def dtm_normals(cam, grid1, t):
    E, f, r, u, F, W, H = cam
    cols, rows = np.meshgrid(np.arange(W) + 0.5, np.arange(H) + 0.5)
    ok = np.isfinite(t)
    D = dirs(cam, cols[ok], rows[ok])
    P = E[None] + t[ok][:, None] * D
    # footprint prefilter: Gaussian sigma = 0.29 x the pixel width at the hit (a box filter's sigma)
    fp = t[ok] / F
    levels = [0.0, 0.5, 1.0, 2.0, 4.0, 8.0]
    N = np.zeros((ok.sum(), 3))
    lvl = np.abs(np.log2(np.maximum(0.29 * fp, 0.25))[:, None] - np.log2(np.maximum(levels, 0.25))[None]).argmin(1)
    z = np.where(np.isfinite(grid1.z), grid1.z, np.nanmean(grid1.z))
    for li, sg in enumerate(levels):
        m = lvl == li
        if not m.any():
            continue
        zs = ndimage.gaussian_filter(z, sg) if sg > 0 else z
        gy, gx = np.gradient(zs, 1.0)
        nx = -grid1.at(gx, P[m, 0], P[m, 1]); ny = grid1.at(gy, P[m, 0], P[m, 1])  # rows run south
        N[m] = np.stack([nx, ny, np.ones_like(nx)], 1)
    N /= np.linalg.norm(N, axis=1, keepdims=True)
    img = np.full((H, W, 3), np.nan, np.float32); img[ok] = N
    return img


def bands(L, mask):
    out = []
    for s0, s1 in [(0.5, 1), (1, 2), (2, 4), (4, 8), (8, 16)]:
        b = ndimage.gaussian_filter(L, s0) - ndimage.gaussian_filter(L, s1)
        out.append(b[mask])
    return out


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    light = (250.0, 30.0)
    if "--light" in sys.argv:
        light = tuple(float(x) for x in sys.argv[sys.argv.index("--light") + 1].split(","))
        args.remove(sys.argv[sys.argv.index("--light") + 1])
    outp, dumps = args[0], args[1:]
    meta = json.loads(Path(dumps[0]).with_suffix(".json").read_text())
    cam = camera(meta)
    W, H = meta["width"], meta["height"]
    E = cam[0]
    box = (E[0] - 1000, E[0] + 1000, E[1] - 1000, E[1] + 1000)
    tip = E + 30_000 * cam[1]
    box = (min(box[0], tip[0]) - 3000, max(box[1], tip[0]) + 3000, min(box[2], tip[1]) - 3000, max(box[3], tip[1]) + 3000)
    g5 = load_box(DATA / "derived/terrain/t18/truth_dem_5m.tif", box)
    cache = Path(outp).with_suffix(".t.npy")
    if cache.exists():
        t = np.load(cache)
    else:
        # the 1 m window: where the coarse rays land (2 to 30 km), clipped to the mosaic
        g1 = dtm_1m((max(box[0], 419994), min(box[1], 450006), max(box[2], 4489994), min(box[3], 4510006)))
        t = raycast(cam, g5, g1)
        np.save(cache, t)
    g1 = dtm_1m((max(box[0], 419994), min(box[1], 450006), max(box[2], 4489994), min(box[3], 4510006)))
    nd = dtm_normals(cam, g1, t)
    az, el = math.radians(light[0]), math.radians(light[1])
    s = np.array([math.sin(az) * math.cos(el), math.cos(az) * math.cos(el), math.sin(el)])
    Ld = np.clip(nd @ s, 0, None)
    enu = np.array(meta["enu"])  # rows: east, north, up (ECEF) at the target
    slope = np.degrees(np.arccos(np.clip(nd[..., 2], -1, 1)))
    edge = ndimage.maximum_filter(np.abs(np.nan_to_num(np.log(np.where(t > 0, t, 1)))), 5) - ndimage.minimum_filter(np.nan_to_num(np.log(np.where(t > 0, t, 1))), 5)
    res = {"light_az_el": light, "views": {}}
    for dp in dumps:
        ne = np.fromfile(dp, np.float32).reshape(H, W, 3) @ enu.T
        valid = (np.abs(ne).sum(-1) > 0) & np.isfinite(t) & (t > 2000) & (t < 30000) & (slope > 30) & (edge < 0.05)
        Le = np.clip(ne @ s, 0, None)
        Lf = np.where(valid, Le, 0.0); Df = np.where(valid, np.nan_to_num(Ld), 0.0)
        be, bd = bands(Lf, valid), bands(Df, valid)
        ang = np.degrees(np.arccos(np.clip((ne * np.nan_to_num(nd)).sum(-1), -1, 1)))[valid]
        r = {"pixels": int(valid.sum()), "km_p10_p50_p90": (np.percentile(t[valid], [10, 50, 90]) / 1000).round(2).tolist(),
             "mean_shade_engine_dtm": [float(Le[valid].mean()), float(Ld[valid].mean())],
             "normal_angle_deg_p50_p90": np.percentile(ang, [50, 90]).round(2).tolist(),
             "band_px": ["0.5-1", "1-2", "2-4", "4-8", "8-16"],
             "ratio": [float(a.std() / b.std()) for a, b in zip(be, bd)],
             "corr": [float(np.corrcoef(a, b)[0, 1]) for a, b in zip(be, bd)],
             "dtm_std": [float(b.std()) for b in bd]}
        res["views"][Path(dp).name] = r
        print(Path(dp).name, json.dumps(r))
    Path(outp).write_text(json.dumps(res, indent=1))
    np.save(Path(outp).with_suffix(".dtmshade.npy"), np.nan_to_num(Ld).astype(np.float16))


if __name__ == "__main__":
    main()
