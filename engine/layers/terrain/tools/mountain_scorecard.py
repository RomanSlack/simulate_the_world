"""Distant-mountain scorecard (terrain-0018).

3x crops of owner-view (fov 40) renders from the Valley View standpoint at the Wasatch and the Oquirrhs, rendered by
the live engine (`apps/stw --stand`), scored against a measured DEM and, where one exists, a
reference photo:

  silhouette  skyline row per column, engine vs the DEM's horizon traced from the same eye
              (Earth curvature, no refraction: the engine draws none). Reported as RMS in px
              after removing the median offset (shape), plus that offset (pose, datum).
  relief      local contrast spectrum of linear luminance on terrain pixels: std of
              difference-of-Gaussians bands (1-2, 2-4, 4-8 px) over the mean. Photos are scored
              the same way (alignment free; their angular pixel size is close, not equal).
  shading     p95/p5 luminance ratio and the fraction of terrain pixels darker than half the
              median (cast shadow, occluded gullies).

Usage:
  python -I mountain_scorecard.py views                     # print the view list and poses
  python -I mountain_scorecard.py score --dem DEM.tif --runs NAME=DIR ... --out scores.json

DIR/<view>/shot-00000.ppm is the plain render (full frame; scored on the central third), DIR/<view>_dbg/shot-00000.ppm the same pose with
--debug-levels (terrain in bright level colours: the sky mask).
"""

import argparse
import json
import math
import sys
from pathlib import Path

import numpy as np
from PIL import Image
from pyproj import Geod, Proj, Transformer
from scipy import ndimage

STAND = (40.701214, -111.858794)  # Valley View standpoint (terrain-0013)
EYE_M = 1.7
W, H = 1920, 1080
R_EARTH = 6_371_000.0
# UTM 12N grid north vs true north at the standpoint (pyproj meridian convergence, -0.56
# deg here): grid azimuth = true azimuth - convergence. Checked: with it the engine's
# skyline over its own Copernicus pages matches the DEM's to 0.5-2 px RMS; without, 4-6 px.
CONV_DEG = Proj("EPSG:26912").get_factors(STAND[1], STAND[0]).meridian_convergence
REFS = Path("/data/stw/refs/valley-view/photos")

FOV = 40.0  # the owner view's vertical fov; scores use the central third (a 3x crop)
CROP = (slice(H // 3, 2 * H // 3), slice(W // 3, 2 * W // 3))
# name: (lat, lon of the aim point, photo id or None). A true fov 8-13 telephoto needs about
# 200k clusters at the standpoint, more than the 131,072-slot pool (terrain-0015), so the
# scorecard crops what the owner sees instead.
TARGETS = {
    "olympus": (40.6539, -111.7708, "vv014"),
    "twin_peaks": (40.5946, -111.7253, "vv001"),
    "lone_peak": (40.5267, -111.7556, "vv009"),
    "oquirrh_farnsworth": (40.6597, -112.2042, "vv013"),
}


def views(dem=None):
    """Heading, pitch (deg) from the standpoint to each target; pitch aims at the summit when
    a DEM is given, else at 0."""
    t = Transformer.from_crs("EPSG:4326", "EPSG:26912", always_xy=True)
    ce, cn = t.transform(STAND[1], STAND[0])
    out = {}
    for name, (la, lo, photo) in TARGETS.items():
        fov = FOV
        e, n = t.transform(lo, la)
        hd = Geod(ellps="WGS84").inv(STAND[1], STAND[0], lo, la)[0] % 360.0  # true north, as the engine
        d = math.hypot(e - ce, n - cn)
        pitch = 0.0
        if dem is not None:
            z0 = dem.height(ce, cn) + EYE_M
            # summit one third down the crop (crop height fov / 3)
            pitch = math.degrees(math.atan2(dem.height(e, n) - d * d / (2 * R_EARTH) - z0, d)) - fov / 3 * (0.5 - 1 / 3)
        out[name] = {"heading": round(hd, 3), "pitch": round(pitch, 3), "fov": fov, "dist_km": round(d / 1000, 2), "photo": photo}
    return out


class Dem:
    def __init__(self, path):
        import rasterio
        with rasterio.open(path) as s:
            self.z = s.read(1).astype(np.float32)
            self.tr = s.transform
            nod = s.nodata
        if nod is not None:
            self.z[self.z == nod] = np.nan
        self.res = self.tr.a

    def rc(self, e, n):
        return (self.tr.f - n) / -self.tr.e - 0.5, (e - self.tr.c) / self.tr.a - 0.5

    def height(self, e, n):
        r, c = self.rc(np.asarray(e, float), np.asarray(n, float))
        return ndimage.map_coordinates(self.z, [np.atleast_1d(r), np.atleast_1d(c)], order=1, cval=np.nan)[0] if np.ndim(e) == 0 else \
            ndimage.map_coordinates(self.z, [r, c], order=1, cval=np.nan)

    def horizon(self, az_deg, z0, ce, cn, rmax=60_000.0):
        """Max elevation angle (rad) along each azimuth from the eye at height z0."""
        step = self.res / 2
        d = np.arange(50.0, rmax, step)
        out = np.full(len(az_deg), -0.2)
        for k0 in range(0, len(az_deg), 256):
            az = np.radians(az_deg[k0:k0 + 256])[:, None]
            e = ce + d[None, :] * np.sin(az)
            n = cn + d[None, :] * np.cos(az)
            z = self.height(e.ravel(), n.ravel()).reshape(e.shape)
            ang = np.arctan2(z - d * d / (2 * R_EARTH) - z0, d)
            out[k0:k0 + 256] = np.nanmax(np.where(np.isfinite(ang), ang, -1.0), axis=1)
        return out


def pixel_dirs(heading, pitch, fov):
    """Azimuth and elevation (deg) of every pixel centre: rectilinear, square pixels."""
    f = (H / 2) / math.tan(math.radians(fov) / 2)
    x = np.arange(W) + 0.5 - W / 2
    y = H / 2 - (np.arange(H) + 0.5)
    X, Y = np.meshgrid(x, y)
    # camera frame: forward, right, up; pitch about the right axis
    p = math.radians(pitch)
    fwd = np.cos(p) * f - np.sin(p) * Y
    up = np.sin(p) * f + np.cos(p) * Y
    az = heading + np.degrees(np.arctan2(X, fwd))
    el = np.degrees(np.arctan2(up, np.hypot(X, fwd)))
    return az, el


def skyline_rows(terrain_mask):
    """First terrain row from the top per column (the mask height if none)."""
    any_t = terrain_mask.any(axis=0)
    return np.where(any_t, terrain_mask.argmax(axis=0), terrain_mask.shape[0])


def srgb_to_lin(a):
    a = a / 255.0
    return np.where(a <= 0.04045, a / 12.92, ((a + 0.055) / 1.055) ** 2.4)


def relief(lum, mask):
    m = ndimage.binary_erosion(mask, iterations=10)
    mean = float(lum[m].mean())
    bands = {}
    g = {s: ndimage.gaussian_filter(lum, s) for s in (0.5, 1.0, 2.0, 4.0)}
    for (a, b), name in (((0.5, 1.0), "1-2px"), ((1.0, 2.0), "2-4px"), ((2.0, 4.0), "4-8px")):
        bands[name] = round(float((g[a] - g[b])[m].std() / mean), 5)
    p5, p50, p95 = np.percentile(lum[m], [5, 50, 95])
    return bands, {"p95_over_p5": round(float(p95 / max(p5, 1e-6)), 3), "dark_frac": round(float((lum[m] < 0.5 * p50).mean()), 4)}


_HZ = {}


def score_render(dem, v, plain, dbg):
    img = np.asarray(Image.open(plain).convert("RGB")).astype(np.float64)
    d = np.asarray(Image.open(dbg).convert("RGB")).astype(np.float64)
    # the debug render replaces terrain albedo with level colours and leaves the sky alone
    # (auto exposure differs between the two runs: the sky keeps one brightness ratio,
    # read from the top rows; level-coloured terrain is far brighter in the debug run)
    ratio = d.sum(axis=2) / np.maximum(img.sum(axis=2), 1.0)
    terrain = ratio > 1.15 * np.median(ratio[:10])
    terrain = ndimage.binary_opening(terrain, iterations=1)[CROP]
    img = img[CROP]
    eng = skyline_rows(terrain)
    t = Transformer.from_crs("EPSG:4326", "EPSG:26912", always_xy=True)
    ce, cn = t.transform(STAND[1], STAND[0])
    z0 = float(dem.height(ce, cn)) + EYE_M
    az, el = pixel_dirs(v["heading"], v["pitch"], v["fov"])
    a0, a1 = az.min() - 0.05, az.max() + 0.05
    grid = np.arange(a0, a1, (a1 - a0) / (4 * W))
    key = (v["heading"], v["pitch"], v["fov"])
    if key not in _HZ:  # the DEM horizon depends on the view only, not on the run
        _HZ[key] = np.degrees(dem.horizon(grid - CONV_DEG, z0, ce, cn))
    hz = _HZ[key]
    az, el = az[CROP], el[CROP]
    truth = skyline_rows(el <= np.interp(az, grid, hz))
    hc = terrain.shape[0]
    ok = (eng < hc - 5) & (truth < hc - 5) & (eng > 2) & (truth > 2)
    diff = (eng - truth)[ok].astype(float)
    off = float(np.median(diff)) if diff.size else float("nan")
    lum = srgb_to_lin(img) @ np.array([0.2126, 0.7152, 0.0722])
    bands, shade = relief(lum, terrain)
    return {
        "silhouette_rms_px": round(float(np.sqrt(np.mean((diff - off) ** 2))), 3) if diff.size else None,
        "silhouette_p95_px": round(float(np.percentile(np.abs(diff - off), 95)), 3) if diff.size else None,
        "silhouette_offset_px": round(off, 2),
        "columns": int(ok.sum()),
        "relief": bands,
        "shading": shade,
        "skyline": {"engine": eng.tolist(), "truth": truth.tolist()},
    }


def score_photo(pid):
    img = np.asarray(Image.open(REFS / f"{pid}.jpg").convert("RGB")).astype(np.float64)
    lum = srgb_to_lin(img) @ np.array([0.2126, 0.7152, 0.0722])
    b = img[..., 2] - img[..., 0]
    sky = (b > 40) & (img.mean(axis=2) > 90)
    sky = ndimage.binary_fill_holes(ndimage.binary_opening(sky, iterations=2))
    terrain = ~sky
    terrain[: int(0.05 * img.shape[0])] = False
    bands, shade = relief(lum, terrain)
    return {"relief": bands, "shading": shade}


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    v = sub.add_parser("views")
    v.add_argument("--dem")
    s = sub.add_parser("score")
    s.add_argument("--dem", required=True)
    s.add_argument("--runs", nargs="+", required=True, help="NAME=DIR")
    s.add_argument("--out", required=True)
    s.add_argument("--views", help="views.json the renders used (default: recompute)")
    a = ap.parse_args()
    dem = Dem(a.dem) if a.dem else None
    vs = json.loads(Path(a.views).read_text()) if getattr(a, "views", None) else views(dem)
    if a.cmd == "views":
        print(json.dumps(vs, indent=1))
        return
    res = {"views": vs, "photos": {}, "runs": {}}
    for name, vv in vs.items():
        if vv["photo"]:
            res["photos"][vv["photo"]] = score_photo(vv["photo"])
    for spec in a.runs:
        run, d = spec.split("=", 1)
        res["runs"][run] = {}
        for name, vv in vs.items():
            p, q = Path(d) / name / "shot-00000.ppm", Path(d) / f"{name}_dbg" / "shot-00000.ppm"
            if p.exists() and q.exists():
                res["runs"][run][name] = score_render(dem, vv, p, q)
    Path(a.out).write_text(json.dumps(res))
    for run, rr in res["runs"].items():
        for name, sc in rr.items():
            print(run, name, "sil rms %s px p95 %s off %s" % (sc["silhouette_rms_px"], sc["silhouette_p95_px"], sc["silhouette_offset_px"]),
                  "relief", sc["relief"], "shade", sc["shading"])
    for pid, sc in res["photos"].items():
        print("photo", pid, "relief", sc["relief"], "shade", sc["shading"])


if __name__ == "__main__":
    sys.exit(main())
