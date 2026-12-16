"""trees-conifer-0031: sky view of the ground in canopy gaps, measured on the 2013 lidar 1 m CHM, against the stand's dg.

The stand lights its visible ground with sky x dg + canopy fill x (1 - dg), dg = exp(-1.6 la), la = -ln(1 - c)
(flat ground; stand.slang `stand_fractions`). Here, per 1 km CHM tile (geology lidar_canopy v2 chm1m, 2013
3DEP, 1 m, 40 m margin): ground points (CHM < 1 m) every 2 m inside the tile; for each, the canopy horizon
over 16 azimuths out to 30 m (elevation angle of the CHM tops seen from the ground, the ground taken as
the local plane: terrain relief is the sky term's own) and the sky view factor of a horizontal surface,
SVF = mean over azimuth of cos^2(horizon). Ground in crown shadow: any crown top above the ray to the sun
within 30 m (sun given as azimuth and elevation, default vv014's 283 / 21). Binned by the map cover of
the point's 30 m block (share of CHM over 2 m), which is what the stand's c is.

  python gap_sky_view.py [--sun AZ EL] [--tiles 'pattern'] OUT.json     (pod: CHM_DIR below)
"""
import glob
import json
import math
import os
import sys

import numpy as np

CHM_DIR = os.environ.get("CHM_DIR", "/workspace/stw/derived/geology/lidar_canopy/v2/chm1m")
NAZ, DMAX, STEP, MARGIN, BLOCK = 16, 30, 2, 40, 30
BINS = np.round(np.arange(0.0, 1.01, 0.1), 2)


def tile_stats(path, sun_az, sun_el):
    d = np.load(path)
    can = d["can"].astype(np.float32)
    have = d["have"]
    can = np.where(have & np.isfinite(can), np.maximum(can, 0.0), np.nan)
    H, W = can.shape
    # map cover of each 30 m block, as the stand's c
    tall = np.where(np.isfinite(can), (can > 2.0).astype(np.float32), np.nan)
    nb = (H - 2 * MARGIN) // BLOCK
    sub = tall[MARGIN:MARGIN + nb * BLOCK, MARGIN:MARGIN + nb * BLOCK].reshape(nb, BLOCK, nb, BLOCK)
    cov = np.nanmean(sub, axis=(1, 3))
    ys, xs = np.mgrid[MARGIN:MARGIN + nb * BLOCK:STEP, MARGIN:MARGIN + nb * BLOCK:STEP]
    ys, xs = ys.ravel(), xs.ravel()
    g = np.isfinite(can[ys, xs]) & (can[ys, xs] < 1.0)
    ys, xs = ys[g], xs[g]
    c = cov[(ys - MARGIN) // BLOCK, (xs - MARGIN) // BLOCK]
    dist = np.arange(1, DMAX + 1, dtype=np.float32)
    cos2 = np.zeros(len(ys), np.float32)
    for k in range(NAZ):
        a = 2 * math.pi * k / NAZ
        yy = np.clip(np.round(ys[:, None] - dist[None, :] * math.cos(a)).astype(int), 0, H - 1)  # row grows south
        xx = np.clip(np.round(xs[:, None] + dist[None, :] * math.sin(a)).astype(int), 0, W - 1)
        h = np.nan_to_num(can[yy, xx], nan=0.0)
        el = np.max(np.arctan2(h, dist[None, :]), axis=1)
        cos2 += np.cos(el) ** 2
    svf = cos2 / NAZ
    a = math.radians(sun_az)
    yy = np.clip(np.round(ys[:, None] - dist[None, :] * math.cos(a)).astype(int), 0, H - 1)
    xx = np.clip(np.round(xs[:, None] + dist[None, :] * math.sin(a)).astype(int), 0, W - 1)
    h = np.nan_to_num(can[yy, xx], nan=0.0)
    shade = np.any(h > dist[None, :] * math.tan(math.radians(sun_el)), axis=1)
    return c, svf, shade


def main():
    a = sys.argv[1:]
    sun = (283.0, 21.0)
    if "--sun" in a:
        i = a.index("--sun"); sun = (float(a[i + 1]), float(a[i + 2])); del a[i:i + 3]
    pat = "*.npz"
    if "--tiles" in a:
        i = a.index("--tiles"); pat = a[i + 1]; del a[i:i + 2]
    out = a[0]
    C, S, D = [], [], []
    for p in sorted(glob.glob(os.path.join(CHM_DIR, pat))):
        try:
            c, s, d = tile_stats(p, *sun)
        except Exception as e:  # a tile without data
            print(p, "skipped:", e, flush=True)
            continue
        C.append(c); S.append(s); D.append(d)
        print(os.path.basename(p), len(c), flush=True)
    C, S, D = np.concatenate(C), np.concatenate(S), np.concatenate(D)
    rows = []
    for lo, hi in zip(BINS[:-1], BINS[1:]):
        m = np.isfinite(C) & (C >= lo) & (C < hi + (1e-6 if hi >= 1 else 0))
        if m.sum() < 200:
            continue
        cm = float(np.mean(C[m]))
        rows.append({"cover": [float(lo), float(hi)], "cover_mean": round(cm, 3), "ground_points": int(m.sum()),
                     "svf_gap_mean": round(float(S[m].mean()), 3), "svf_gap_p10_p50_p90": [round(float(x), 3) for x in np.percentile(S[m], [10, 50, 90])],
                     "shaded_share": round(float(D[m].mean()), 3),
                     "svf_shaded_mean": round(float(S[m & D].mean()), 3) if (m & D).sum() > 50 else None,
                     "svf_lit_mean": round(float(S[m & ~D].mean()), 3) if (m & ~D).sum() > 50 else None,
                     "stand_dg": round((1 - min(cm, 0.999)) ** 1.6, 3)})
    res = {"chm_dir": CHM_DIR, "sun_az_el": sun, "points": int(len(C)), "bins": rows}
    json.dump(res, open(out, "w"), indent=1)
    for r in rows:
        print(r)


if __name__ == "__main__":
    main()
