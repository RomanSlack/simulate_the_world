"""Camera pose of an alpine basin photo (bench/alpine) from its skyline against the 5 m lidar DEM.

Near skylines (0.3 to 2 km cirque walls) make the eye position matter as much as the angles, so every
eye on a grid inside --box gets an exhaustive angle search: the DEM horizon over 360 deg (0.1 deg),
then every heading (0.25 deg) and pitch (0.4 deg) with roll 0, scored by the median absolute skyline
residual in px. The best --keep eyes are then refined with least squares over (east, north, heading,
pitch, roll), focal fixed from EXIF. Headings are grid (UTM 12N) azimuths; views.json takes true
heading (heading_true = heading_grid + convergence, printed).

  python bench/alpine/resect.py PHOTO --focal-px F --box E0 E1 N0 N1 [--step 10] [--hag 1.6]
         [--cols C0 C1] [--max-row R] [--out pose.json]
"""
import argparse
import json
import math
import sys
from pathlib import Path

import numpy as np
import rasterio
from rasterio.windows import from_bounds
from scipy import ndimage, optimize

sys.path.insert(0, str(Path(__file__).resolve().parent))
from skyline import skyline  # noqa: E402

DEM = "/data/stw/derived/terrain/t18/truth_dem_5m.tif"
R_EARTH = 6_371_000.0
D = np.concatenate([np.arange(12, 300, 3.0), np.geomspace(300, 12000, 220)])


class Dem:
    def __init__(self, box, margin=13000):
        with rasterio.open(DEM) as s:
            w = from_bounds(box[0] - margin, box[2] - margin, box[1] + margin, box[3] + margin, s.transform)
            w = w.round_offsets().round_lengths()
            self.z = s.read(1, window=w, boundless=True, fill_value=np.nan).astype(np.float32)
            self.tr = s.window_transform(w)

    def h(self, e, n, order=1):
        r = (self.tr.f - n) / -self.tr.e - 0.5
        c = (e - self.tr.c) / self.tr.a - 0.5
        return ndimage.map_coordinates(self.z, [r, c], order=order, cval=np.nan)

    def horizon(self, e, n, z0, az_deg):
        az = np.radians(az_deg)[:, None]
        hz = self.h((e + D * np.sin(az)).ravel(), (n + D * np.cos(az)).ravel()).reshape(len(az_deg), len(D))
        return np.degrees(np.nanmax(np.arctan2(hz - D * D / (2 * R_EARTH) - z0, D), axis=1))


def rays(x, y, f, heading, pitch, roll):
    """Pixel offsets (x right, y up, from centre) to (azimuth, elevation) in deg."""
    cr, sr = math.cos(math.radians(roll)), math.sin(math.radians(roll))
    x, y = cr * x - sr * y, sr * x + cr * y
    pr = math.radians(pitch)
    fwd = math.cos(pr) * f - math.sin(pr) * y
    up = math.sin(pr) * f + math.cos(pr) * y
    return heading + np.degrees(np.arctan2(x, fwd)), np.degrees(np.arctan2(up, np.hypot(x, fwd)))


def convergence(e, n):
    from pyproj import Transformer
    inv = Transformer.from_crs(26912, 4326, always_xy=True); fwd = Transformer.from_crs(4326, 26912, always_xy=True)
    lon, lat = inv.transform(e, n)
    e2, n2 = fwd.transform(lon, lat + 0.01)
    return -math.degrees(math.atan2(e2 - e, n2 - n)), lat, lon  # true = grid + this


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("photo"); ap.add_argument("--focal-px", type=float, required=True)
    ap.add_argument("--box", type=float, nargs=4, required=True); ap.add_argument("--step", type=float, default=10)
    ap.add_argument("--hag", type=float, default=1.6); ap.add_argument("--cols", type=int, nargs=2, default=[0, 99999])
    ap.add_argument("--max-row", type=int, default=None); ap.add_argument("--keep", type=int, default=8)
    ap.add_argument("--pitch", type=float, nargs=2, default=[-8, 20]); ap.add_argument("--out")
    ap.add_argument("--shore", type=float, nargs=2, metavar=("LEVEL", "REACH"),
                    help="only eyes within REACH m of DEM cells at the lake LEVEL (orthometric m, +-0.3) and under LEVEL + 4 m")
    a = ap.parse_args()
    W, H, cols, rows, _ = skyline(a.photo, a.cols[0], a.cols[1], a.max_row)
    k = np.linspace(0, len(cols) - 1, min(len(cols), 160)).astype(int)
    x, y = cols[k] - W / 2, H / 2 - rows[k]
    f = a.focal_px
    dem = Dem(a.box)
    azg = np.arange(0, 360, 0.1)
    heads = np.arange(0, 360, 0.25)
    pitches = np.arange(a.pitch[0], a.pitch[1] + 1e-6, 0.4)
    rel = [rays(x, y, f, 0.0, p, 0.0) for p in pitches]
    ppd = f * math.pi / 180
    best = []
    eyes = [(e, n) for e in np.arange(a.box[0], a.box[1] + 1, a.step) for n in np.arange(a.box[2], a.box[3] + 1, a.step)]
    if a.shore:
        lv, reach = a.shore
        ge, gn = np.meshgrid(np.arange(a.box[0], a.box[1] + 1, 2.0), np.arange(a.box[2], a.box[3] + 1, 2.0))
        lake = np.abs(dem.h(ge.ravel(), gn.ravel()) - lv) < 0.3
        lake = ndimage.binary_opening(lake.reshape(ge.shape), np.ones((5, 5)))
        dl = ndimage.distance_transform_edt(~lake) * 2.0
        def ok(e, n):
            i, j = int(round((n - a.box[2]) / 2)), int(round((e - a.box[0]) / 2))
            z = float(dem.h(np.array([e]), np.array([n]))[0])
            return 0 < dl[i, j] <= reach and z < lv + 4
        eyes = [q for q in eyes if ok(*q)]
        print(f"{len(eyes)} shore eyes", file=sys.stderr)
    for e, n in eyes:
        if True:
            zg = float(dem.h(np.array([e]), np.array([n]))[0])
            if not np.isfinite(zg):
                continue
            ang = dem.horizon(e, n, zg + a.hag, azg)
            for pi, (da, el) in enumerate(rel):
                idx = np.round((heads[:, None] + da[None, :]) / 0.1).astype(int) % len(azg)
                med = np.median(np.abs(el[None, :] - ang[idx]), axis=1) * ppd
                j = int(np.argmin(med))
                best.append((float(med[j]), float(e), float(n), float(heads[j]), float(pitches[pi]), zg))
    best.sort()
    # one candidate per eye, then refine the best
    seen, cand = set(), []
    for b in best:
        if (b[1], b[2]) in seen:
            continue
        seen.add((b[1], b[2])); cand.append(b)
        if len(cand) >= a.keep:
            break

    def res(p):
        e, n, h, pt, rl = p
        zg = float(dem.h(np.array([e]), np.array([n]))[0])
        az, el = rays(x, y, f, h, pt, rl)
        hz = dem.horizon(e, n, zg + a.hag, az % 360)
        return (el - hz) * ppd

    out = []
    for c in cand:
        r = optimize.least_squares(res, [c[1], c[2], c[3], c[4], 0.0], loss="soft_l1", f_scale=3.0,
                                   x_scale=[5, 5, 0.1, 0.1, 0.1], diff_step=[1e-5, 1e-7, 1e-4, 1e-3, 1e-3])
        ev = np.abs(res(r.x))
        e, n, h, pt, rl = map(float, r.x)
        conv, lat, lon = convergence(e, n)
        out.append(dict(median_px=float(np.median(ev)), p90_px=float(np.percentile(ev, 90)), grid_median_px=c[0],
                        e=e, n=n, lat=lat, lon=lon, heading_grid=h, heading_true=h + conv, pitch=pt, roll=rl,
                        hag=a.hag, z_ground=float(dem.h(np.array([e]), np.array([n]))[0]), focal_px=f, n_cols=len(x)))
    out.sort(key=lambda o: o["median_px"])
    for o in out[:5]:
        print(json.dumps({k: (round(v, 6) if isinstance(v, float) else v) for k, v in o.items()}))
    if a.out:
        Path(a.out).write_text(json.dumps(out, indent=1))


if __name__ == "__main__":
    main()
