"""Camera pose of a reference photo from its skyline against a DEM (terrain-0018).

The skyline (first non-sky row per column) is matched to the DEM horizon traced from a
candidate eye. Unknowns: east, north, eye height above ground, heading, pitch, roll and
optionally the focal length in px (a crop of the frame changes it; bounded to 0.8-1.25x the EXIF focal). For each eye on a grid
the three angles (and focal) are solved by robust least squares on the elevation residual;
the grid is refined around the best eye. Residuals are reported in photo px.

  python -I resect_photo.py --photo vv014.jpg --dem truth_dem_5m.tif --focal-mm 55 --sensor-mm 23.6 \
      --box E0 E1 N0 N1 --target E N [--free-focal] --out pose.json

Pinhole camera, principal point at the image centre, square pixels. No refraction (eyes
within 10 km of the skyline: under 0.3 m of apparent lift). Earth curvature d^2 / 2R.
"""

import argparse
import json
import math
import sys
from pathlib import Path

import numpy as np
from PIL import Image
from pyproj import Proj, Transformer
from scipy import ndimage, optimize

R_EARTH = 6_371_000.0


def photo_skyline(path):
    img = np.asarray(Image.open(path).convert("RGB")).astype(np.float64)
    b = img[..., 2] - img[..., 0]
    sky = (b > 40) & (img.mean(axis=2) > 90)
    sky = ndimage.binary_fill_holes(ndimage.binary_opening(sky, iterations=2))
    terrain = ~sky
    terrain[:5] = False
    rows = terrain.argmax(axis=0).astype(float)
    ok = terrain.any(axis=0) & (rows > 5) & (rows < img.shape[0] - 5)
    return img.shape[1], img.shape[0], np.arange(img.shape[1])[ok] + 0.5, rows[ok], sky


class Dem:
    def __init__(self, path, box):
        import rasterio
        from rasterio.windows import from_bounds
        with rasterio.open(path) as s:
            w = from_bounds(box[0], box[2], box[1], box[3], s.transform).round_offsets().round_lengths()
            # boundless: a box past the DEM's top or left edge must not shift the window (heights off by
            # hundreds of m); cells outside the DEM read NaN and drop out of the horizon
            self.z = s.read(1, window=w, boundless=True, fill_value=np.nan).astype(np.float32)
            self.tr = s.window_transform(w)
        self.res = self.tr.a

    def height(self, e, n):
        r = (self.tr.f - n) / -self.tr.e - 0.5
        c = (e - self.tr.c) / self.tr.a - 0.5
        return ndimage.map_coordinates(self.z, [r, c], order=1, cval=np.nan)

    def horizon(self, az_deg, z0, ce, cn, rmax):
        """Max elevation angle (deg) per azimuth from the eye at height z0 (true = grid here)."""
        d = np.arange(30.0, rmax, self.res / 2)
        az = np.radians(az_deg)[:, None]
        z = self.height((ce + d * np.sin(az)).ravel(), (cn + d * np.cos(az)).ravel()).reshape(len(az_deg), len(d))
        ang = np.arctan2(z - d * d / (2 * R_EARTH) - z0, d)
        return np.degrees(np.nanmax(np.where(np.isfinite(ang), ang, -1.0), axis=1))


def rays(cols, rows, W, H, f, heading, pitch, roll):
    """Azimuth, elevation (deg) of pixel centres for a camera with heading/pitch/roll (deg)."""
    x = cols - W / 2
    y = H / 2 - rows
    cr, sr = math.cos(math.radians(roll)), math.sin(math.radians(roll))
    x, y = cr * x - sr * y, sr * x + cr * y
    p = math.radians(pitch)
    fwd = math.cos(p) * f - math.sin(p) * y
    up = math.sin(p) * f + math.cos(p) * y
    return heading + np.degrees(np.arctan2(x, fwd)), np.degrees(np.arctan2(up, np.hypot(x, fwd)))


FOCAL_BOUND = (0.8, 1.25)  # free focal stays within this factor of the EXIF focal


def fit_angles(cols, rows, W, H, f0, az_grid, hz, x0, free_focal):
    # Residuals are angles converted to px at the fixed f0: scaling by the free focal let the fit
    # shrink every residual by shrinking f (focal -> 0 gave 0 px RMS). The focal is also bounded.
    def res(p):
        hd, pt, rl = p[:3]
        f = p[3] if free_focal else f0
        az, el = rays(cols, rows, W, H, f, hd, pt, rl)
        return (el - np.interp(az, az_grid, hz)) * math.radians(1) * f0
    x0 = list(x0) + ([f0] if free_focal else [])
    lo = [-np.inf] * 3 + ([f0 * FOCAL_BOUND[0]] if free_focal else [])
    hi = [np.inf] * 3 + ([f0 * FOCAL_BOUND[1]] if free_focal else [])
    r = optimize.least_squares(res, x0, bounds=(lo, hi), loss="soft_l1", f_scale=3.0,
                               x_scale=[0.1, 0.1, 0.1] + ([f0 * 0.01] if free_focal else []))
    e = res(r.x)
    return r.x, float(np.sqrt(np.mean(e ** 2))), float(np.median(np.abs(e))), float(np.percentile(np.abs(e), 95))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--photo", required=True)
    ap.add_argument("--dem", required=True)
    ap.add_argument("--focal-mm", type=float, required=True)
    ap.add_argument("--sensor-mm", type=float, required=True, help="sensor width")
    ap.add_argument("--box", type=float, nargs=4, required=True, help="E0 E1 N0 N1 of candidate eyes (UTM 12N)")
    ap.add_argument("--target", type=float, nargs=2, required=True, help="E N the photo centres on, for the first heading")
    ap.add_argument("--target-px", type=float, nargs=2, help="col row of the target in the photo (default centre)")
    ap.add_argument("--heights", type=float, nargs="+", default=[2.0, 8.0, 20.0])
    ap.add_argument("--step", type=float, default=400.0)
    ap.add_argument("--rmax", type=float, default=20_000.0)
    ap.add_argument("--az-step", type=float, default=0.02)
    ap.add_argument("--free-focal", action="store_true")
    ap.add_argument("--out", required=True)
    a = ap.parse_args()

    W, H, cols, rows, _ = photo_skyline(a.photo)
    f0 = a.focal_mm / a.sensor_mm * W
    tcol, trow = a.target_px or (W / 2, H / 2)
    m = a.rmax + 2000
    dem = Dem(a.dem, (a.box[0] - m, a.box[1] + m, a.box[2] - m, a.box[3] + m))
    te, tn = a.target
    tz = float(dem.height(np.array([te]), np.array([tn]))[0])
    print(f"photo {W}x{H}, skyline columns {len(cols)}, f {f0:.1f} px, target height {tz:.0f} m", flush=True)

    def solve(e, n, hag, x0=None):
        zg = float(dem.height(np.array([e]), np.array([n]))[0])
        if not np.isfinite(zg):
            return None
        z0 = zg + hag
        d = math.hypot(te - e, tn - n)
        az_t = math.degrees(math.atan2(te - e, tn - n))
        el_t = math.degrees(math.atan2(tz - d * d / (2 * R_EARTH) - z0, d))
        if x0 is None:
            x0 = (az_t - math.degrees(math.atan2(tcol - W / 2, f0)), el_t - math.degrees(math.atan2(H / 2 - trow, f0)), 0.0)
        half = math.degrees(math.atan2(W / 2, f0 * 0.8)) + 3
        az_grid = np.arange(x0[0] - half, x0[0] + half, a.az_step)
        hz = dem.horizon(az_grid, z0, e, n, a.rmax)
        p, rms, med, p95 = fit_angles(cols, rows, W, H, f0, az_grid, hz, x0, a.free_focal)
        return {"e": e, "n": n, "hag": hag, "z_ground": zg, "heading_grid": p[0], "pitch": p[1], "roll": p[2],
                "focal_px": p[3] if a.free_focal else f0, "rms_px": rms, "median_px": med, "p95_px": p95, "dist_target_m": d}

    best = None
    step = a.step
    E = np.arange(a.box[0], a.box[1] + 1, step)
    N = np.arange(a.box[2], a.box[3] + 1, step)
    cand = [(e, n) for e in E for n in N]
    while True:
        results = []
        for e, n in cand:
            for hag in a.heights:
                r = solve(e, n, hag)
                if r:
                    results.append(r)
        results.sort(key=lambda r: r["rms_px"])
        best = results[0]
        print(f"step {step:.0f} m: {len(results)} eyes, best E {best['e']:.0f} N {best['n']:.0f} h {best['hag']} "
              f"rms {best['rms_px']:.2f} px (next {results[1]['rms_px']:.2f}, {results[min(5, len(results) - 1)]['rms_px']:.2f})", flush=True)
        if step <= 25:
            break
        step /= 4
        k = np.arange(-4, 5) * step
        seeds = results[:3]
        cand = sorted({(s["e"] + de, s["n"] + dn) for s in seeds for de in k for dn in k})
    # eye height: finer sweep at the best eye
    hs = [best["hag"] * s for s in (0.5, 0.75, 1.0, 1.5, 2.0)] + [1.7, 40.0]
    best = min((solve(best["e"], best["n"], h) for h in hs), key=lambda r: r["rms_px"])
    tf = Transformer.from_crs("EPSG:26912", "EPSG:4326", always_xy=True)
    lon, lat = tf.transform(best["e"], best["n"])
    conv = Proj("EPSG:26912").get_factors(lon, lat).meridian_convergence
    best.update({"lat": lat, "lon": lon, "heading_true": (best["heading_grid"] + conv) % 360.0,
                 "fov_v_deg": 2 * math.degrees(math.atan2(H / 2, best["focal_px"])),
                 "fov_h_deg": 2 * math.degrees(math.atan2(W / 2, best["focal_px"])), "columns": int(len(cols))})
    Path(a.out).write_text(json.dumps(best, indent=1))
    print(json.dumps(best, indent=1))


if __name__ == "__main__":
    sys.exit(main())
