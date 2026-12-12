"""trees-conifer-0032 step 0: canopy shadow on stand-on-rock (class 1) cells at the satellite overpass vs as
the camera sees them, measured from the 2013 1 m lidar CHM (the lead's request: measure the term rock1
inferred as about 1.47 on vv014's face before building on it).

Per class-1 cell (38 m, from the geology field; list from rock1's decoder, cells1.json: lat, lon, f, rho Y):
every 1 m CHM pixel is gap ground (CHM < 1 m) or crown top (CHM >= 2 m). Each pixel is marched toward
the sun (up to 80 m) against DSM = DTM + CHM: shaded by canopy if the DSM rises above the ray where the CHM
is over 1 m. Pixels shaded or hidden by the terrain alone (DTM) are left out in both geometries: the
engine draws terrain shadow itself.
  overpass: HLS, nadir view, sun at OVERPASS (all pixels visible)
  photo:    the camera (vv014 eye) view, evening sun; a pixel counts only if visible from the camera
            (the ray toward the camera clears the DSM)
A pixel's brightness is rho_px (lit + s (1 - lit)), s the shade-to-sun irradiance ratio, rho_px the
rock gap reflectance A_GAP or the crown-top reflectance A_CROWN. The cell factor is the mean over
visible pixels (photo) over the mean over all pixels (overpass): what the photo's cell mean is
relative to the satellite's, beyond Lambert shading (which both the engine and this ratio leave out).
Summary f-weighted like rock1's split, by f bin and overall, for s in S_LIST.

  python overpass_shadow.py cells1.json OUT.json     (pod: CHM_DIR, numpy + pyproj)
"""
import glob
import json
import math
import os
import sys

import numpy as np
from pyproj import Transformer

CHM_DIR = os.environ.get("CHM_DIR", "/workspace/stw/derived/geology/lidar_canopy/v2/chm1m")
CAM_LATLON, CAM_Z = (40.684627, -111.797970), 1509.2 + 5.0  # vv014 eye: DEM (t18 truth 5 m) + 5 m
OVERPASS = (65.8, None)  # HLS 2021-06-22 18:08 UTC (rock1); azimuth from NOAA below
OVERPASS_UTC = (2021, 6, 22, 18, 8)
PHOTO_SUN = (21.28, 282.82)  # vv014, lighting-gi vv014_path.json
A_GAP, A_CROWN = 0.1225, 0.05  # Y: quartzite pure-cell median (rock1), sunlit conifer crown (assumed)
S_LIST = (0.1, 0.2, 0.3)
CELL_M = 38.2
STEPS = np.arange(1, 81, dtype=np.float32)


def noaa_az_el(y, mo, d, h, mi, lat, lon):
    from datetime import datetime, timezone
    sys.path.insert(0, os.environ.get("LGI_TOOLS", "layers/lighting-gi/tools"))
    import vv014_path_lrt as vp
    el, _, az = vp.noaa_sun(datetime(y, mo, d, h, mi, tzinfo=timezone.utc), lat, lon)
    return el, az


def march(dsm, can, dtm, r0, c0, z0, az, el, steps, H, W):
    """(canopy-blocked, terrain-blocked) for pixels (r0, c0) at heights z0 along (az, el); row grows south."""
    dr, dc = -math.cos(math.radians(az)), math.sin(math.radians(az))
    rr = np.clip(np.round(r0[:, None] + dr * steps[None]).astype(int), 0, H - 1)
    cc = np.clip(np.round(c0[:, None] + dc * steps[None]).astype(int), 0, W - 1)
    ray = z0[:, None] + steps[None] * math.tan(math.radians(el))
    terr = (dtm[rr, cc] > ray).any(1)
    canb = ((dsm[rr, cc] > ray) & (can[rr, cc] > 1.0)).any(1)
    return canb, terr


def main():
    cells = np.array(json.load(open(sys.argv[1])))
    utm = Transformer.from_crs(4326, 26912, always_xy=True)
    e, n = utm.transform(cells[:, 1], cells[:, 0])
    ce, cn = utm.transform(CAM_LATLON[1], CAM_LATLON[0])
    oel, oaz = noaa_az_el(*OVERPASS_UTC, float(np.median(cells[:, 0])), float(np.median(cells[:, 1])))
    print(f"overpass sun el {oel:.1f} az {oaz:.1f}; photo sun el {PHOTO_SUN[0]} az {PHOTO_SUN[1]}", flush=True)
    rows = []
    tiles = {}
    for t, (x, y) in enumerate(zip(e, n)):
        tiles.setdefault(f"{int(x // 1000)}_{int(y // 1000)}", []).append(t)
    for key, idx in sorted(tiles.items()):
        p = os.path.join(CHM_DIR, key + ".npz")
        if not os.path.exists(p):
            continue
        d = np.load(p)
        can = np.nan_to_num(d["can"].astype(np.float32), nan=0.0)
        have = d["have"]
        dtm = d["dtm"].astype(np.float32)
        H, W = can.shape
        ux0, uy1 = float(d["ux0"]), float(d["uy1"])
        if not np.isfinite(dtm[have]).all() or np.nanmedian(dtm[have]) < 1000:
            dtm = dtm + float(d["ground_offset"])  # stored relative (checked on the first tile)
        dtm = np.where(np.isfinite(dtm), dtm, np.nanmedian(dtm))
        dsm = dtm + can
        for t in idx:
            c_ = int(e[t] - ux0); r_ = int(uy1 - n[t])
            h = int(CELL_M / 2)
            r0, r1, c0, c1 = r_ - h, r_ + h, c_ - h, c_ + h
            if r0 < 0 or c0 < 0 or r1 > H or c1 > W:
                continue
            rr, cc = np.mgrid[r0:r1, c0:c1]
            rr, cc = rr.ravel(), cc.ravel()
            ok = have[rr, cc]
            ch = can[rr, cc]
            gap, crown = ok & (ch < 1.0), ok & (ch >= 2.0)
            use = gap | crown
            if use.sum() < 200:
                continue
            rr, cc, gap = rr[use], cc[use], gap[use]
            z0 = dsm[rr, cc] + 0.3
            refl = np.where(gap, A_GAP, A_CROWN)
            # overpass: nadir, sun at (oel, oaz)
            cb_o, tb_o = march(dsm, can, dtm, rr, cc, z0, oaz, oel, STEPS, H, W)
            # photo: evening sun, and visibility toward the camera
            cb_p, tb_p = march(dsm, can, dtm, rr, cc, z0, PHOTO_SUN[1], PHOTO_SUN[0], STEPS, H, W)
            px_e, px_n = ux0 + cc + 0.5, uy1 - rr - 0.5
            dist = np.hypot(ce - px_e, cn - px_n)
            vaz = float(np.degrees(np.arctan2(ce - e[t], cn - n[t])) % 360)
            vel = float(np.degrees(np.arctan2(CAM_Z - np.median(z0), np.median(dist))))
            cb_v, tb_v = march(dsm, can, dtm, rr, cc, z0, vaz, vel, STEPS[:60], H, W)
            keep_o = ~tb_o
            keep_p = ~tb_p & ~tb_v  # terrain shadow / occlusion: the engine's own
            vis = keep_p & ~cb_v
            if keep_o.sum() < 100 or vis.sum() < 100:
                continue
            res = {"f": float(cells[t, 2]), "rhoY": float(cells[t, 3]), "gap_share": float(gap.mean()),
                   "gap_lit_overpass": float((~cb_o[gap & keep_o]).mean()) if (gap & keep_o).any() else None,
                   "gap_visible_share_photo": float(gap[vis].mean()), "visible_share": float(vis.sum() / keep_p.sum()),
                   "gap_lit_photo_visible": float((~cb_p[gap & vis]).mean()) if (gap & vis).any() else None,
                   "crown_lit_overpass": float((~cb_o[~gap & keep_o]).mean()) if (~gap & keep_o).any() else None,
                   "crown_lit_photo_visible": float((~cb_p[~gap & vis]).mean()) if (~gap & vis).any() else None,
                   "view_el": vel}
            for s in S_LIST:
                bo = refl * (~cb_o + s * cb_o)
                bp = refl * (~cb_p + s * cb_p)
                res[f"factor_s{s}"] = float(bp[vis].mean() / bo[keep_o].mean())
            rows.append(res)
        print(key, len(rows), flush=True)
    out = {"n_cells": len(rows), "overpass_sun": [oel, oaz], "photo_sun": PHOTO_SUN, "a_gap": A_GAP, "a_crown": A_CROWN, "cells": rows}
    f = np.array([r["f"] for r in rows])
    summ = {}
    for lo, hi in ((0.0, 1.01), (0.6, 1.01), (0.2, 0.6)):
        m = (f >= lo) & (f < hi)
        if m.sum() < 20:
            continue
        def wavg(k):
            v = np.array([r[k] if r[k] is not None else np.nan for r in rows])[m]
            ok = np.isfinite(v)
            return round(float(np.average(v[ok], weights=f[m][ok])), 3)
        summ[f"f[{lo},{hi})"] = {"cells": int(m.sum()), **{k: wavg(k) for k in
                                 ["gap_share", "gap_lit_overpass", "gap_visible_share_photo", "gap_lit_photo_visible",
                                  "crown_lit_overpass", "crown_lit_photo_visible", "visible_share"] + [f"factor_s{s}" for s in S_LIST]}}
    out["summary_f_weighted"] = summ
    json.dump(out, open(sys.argv[2], "w"), indent=1)
    for k, v in summ.items():
        print(k, v)


if __name__ == "__main__":
    main()
