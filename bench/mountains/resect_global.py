"""Global camera pose search for a valley mountain photo (bench/mountains), before resect.py's local fit.

resect_photo.py starts each eye's angle fit from a heading aimed at a target and settles in the
nearest minimum; on a short or hazy skyline the eye grid then fills with equally good wrong poses
(vv009: 6 to 7 px RMS at eyes 10 km apart, headings 49 to 107 deg). Here every eye gets an exhaustive
search instead: the DEM horizon over the heading window, then every (pitch, heading) on a grid,
scored by the median absolute skyline residual in px (robust to wires, clouds and trees on the
skyline). Roll is fixed (0 by default: the photos' poles and wall posts are vertical).

  python bench/mountains/resect_global.py --photo P --dem DEM --focal-px F --cols C0 C1 --max-row R \
      --box E0 E1 N0 N1 --step 250 --heading H0 H1 --pitch P0 P1 --hag 2 [--rmax 30000] --out cand.json
Writes the 20 best (eye, heading, pitch) with their median and p90 residuals.
"""
import argparse
import json
import math
import sys
from pathlib import Path

import numpy as np
import rasterio
from rasterio.windows import from_bounds
from scipy import ndimage

sys.path.insert(0, str(Path(__file__).resolve().parent))
from resect import skyline  # noqa: E402

R_EARTH = 6_371_000.0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--photo", required=True); ap.add_argument("--dem", required=True)
    ap.add_argument("--focal-px", type=float, required=True)
    ap.add_argument("--cols", type=int, nargs=2, required=True); ap.add_argument("--max-row", type=int, required=True)
    ap.add_argument("--box", type=float, nargs=4, required=True); ap.add_argument("--step", type=float, default=250)
    ap.add_argument("--heading", type=float, nargs=2, required=True, help="grid heading window (deg)")
    ap.add_argument("--pitch", type=float, nargs=2, default=[-4, 6]); ap.add_argument("--hag", type=float, nargs="+", default=[2.0])
    ap.add_argument("--rmax", type=float, default=30000); ap.add_argument("--roll", type=float, default=0.0)
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    W, H, cols, rows, _ = skyline(a.photo, a.cols[0], a.cols[1], a.max_row)
    if len(cols) > 400:
        k = np.linspace(0, len(cols) - 1, 400).astype(int); cols, rows = cols[k], rows[k]
    f = a.focal_px
    x = cols - W / 2; y = H / 2 - rows
    cr, sr = math.cos(math.radians(a.roll)), math.sin(math.radians(a.roll))
    x, y = cr * x - sr * y, sr * x + cr * y
    m = a.rmax + 1000
    with rasterio.open(a.dem) as s:
        w = from_bounds(a.box[0] - m, a.box[2] - m, a.box[1] + m, a.box[3] + m, s.transform).round_offsets().round_lengths()
        z = s.read(1, window=w, boundless=True, fill_value=np.nan).astype(np.float32)
        tr = s.window_transform(w)
    def hgt(e, n):
        r = (tr.f - n) / -tr.e - 0.5; c = (e - tr.c) / tr.a - 0.5
        return ndimage.map_coordinates(z, [r, c], order=1, cval=np.nan)
    half = math.degrees(math.atan2(W / 2, f)) + 1
    azg = np.arange(a.heading[0] - half, a.heading[1] + half, 0.02)
    d = np.concatenate([np.arange(30, 2000, 5.0), np.geomspace(2000, a.rmax, 1500)])
    pitches = np.arange(a.pitch[0], a.pitch[1] + 1e-6, 0.05)
    heads = np.arange(a.heading[0], a.heading[1] + 1e-6, 0.02)
    # per pitch: each column's azimuth offset and elevation (deg)
    rel = []
    for p in pitches:
        pr = math.radians(p)
        fwd = math.cos(pr) * f - math.sin(pr) * y; up = math.sin(pr) * f + math.cos(pr) * y
        rel.append((np.degrees(np.arctan2(x, fwd)), np.degrees(np.arctan2(up, np.hypot(x, fwd)))))
    px_per_deg = f * math.pi / 180
    best = []
    E = np.arange(a.box[0], a.box[1] + 1, a.step); N = np.arange(a.box[2], a.box[3] + 1, a.step)
    for e in E:
        for n in N:
            zg = float(hgt(np.array([e]), np.array([n]))[0])
            if not np.isfinite(zg):
                continue
            for hag in a.hag:
                z0 = zg + hag
                az = np.radians(azg)[:, None]
                hz = hgt((e + d * np.sin(az)).ravel(), (n + d * np.cos(az)).ravel()).reshape(len(azg), len(d))
                ang = np.degrees(np.nanmax(np.arctan2(hz - d * d / (2 * R_EARTH) - z0, d), axis=1))
                for pi, p in enumerate(pitches):
                    da, el = rel[pi]
                    idx = np.clip(np.round((heads[:, None] + da[None, :] - azg[0]) / 0.02).astype(int), 0, len(azg) - 1)
                    res = np.abs(el[None, :] - ang[idx]) * px_per_deg
                    med = np.median(res, axis=1)
                    k = int(np.argmin(med))
                    best.append((float(med[k]), float(np.percentile(res[k], 90)), float(e), float(n), hag, float(heads[k]), float(p), zg))
    best.sort()
    out = [dict(zip(["median_px", "p90_px", "e", "n", "hag", "heading_grid", "pitch", "z_ground"], b)) for b in best[:20]]
    Path(a.out).write_text(json.dumps(out, indent=1))
    for b in out[:5]:
        print(json.dumps(b))


if __name__ == "__main__":
    main()
