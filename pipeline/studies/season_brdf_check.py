"""Why the owner view's lower slopes look uniform green against vv001 and vv009: two cheap
candidates, CPU only (rock1, 2026-12-12).

  july:  HLS v2.0 June (10 Jun to 3 Jul, the albedo's window) against early July (4 to 20 Jul),
         2019 to 2023, per-pixel medians over the mountain regions each photo sees (1,500 to
         2,500 m), clear pixels only (Fmask). Windowed COG reads, nothing stored but the result.
  brdf:  MODIS MCD43A1 v6.1 Ross-Thick/Li-Sparse-Reciprocal kernel weights (iso, vol, geo) at
         500 m, around day 173 of 2019 to 2022, evaluated at each view's sun and view geometry
         in the local frame of the terrain (3DEP 1/3 arc-second, 90 m normals), divided by the
         same pixel at nadir view and the local-noon sun (what the albedo pages hold: MODIS NBAR).
         The ratio is the directional factor a Lambertian render with NBAR albedo misses.

Results append to $STW_DATA/studies/season_brdf/results.jsonl.
"""
import json
import math
import os
import sys
import time
from pathlib import Path

import numpy as np

sys.path.insert(0, os.environ.get("TERRAIN_TOOLS", str(Path(__file__).resolve().parents[2] / "layers/terrain/tools")))

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
OUT = STW / "studies/season_brdf"
DEM = STW / "raw/ecology/3dep13/USGS_13_n41w112.tif"
# mountain regions each view sees (lat0, lat1, lon0, lon1), and the viewer and sun time
REGIONS = {
    "owner": ((40.64, 40.72, -111.81, -111.75), (40.701214, -111.858794, 1300.0), "2012-06-25T21:00"),
    "vv001": ((40.58, 40.67, -111.80, -111.73), (40.61, -111.94, 1300.0), "2015-07-05T23:21"),
    "vv009": ((40.50, 40.56, -111.80, -111.74), (40.52, -111.90, 1350.0), "2016-07-06T20:36"),
}
ZBAND = (1500.0, 2500.0)


def save(rec):
    OUT.mkdir(parents=True, exist_ok=True)
    with open(OUT / "results.jsonl", "a") as fh:
        fh.write(json.dumps(rec) + "\n")
    print(json.dumps(rec), flush=True)


def sun(lat, lon, utc):
    """NOAA solar position: (zenith deg, azimuth deg from north, clockwise)."""
    t = time.strptime(utc, "%Y-%m-%dT%H:%M")
    doy, hr = t.tm_yday, t.tm_hour + t.tm_min / 60
    g = 2 * math.pi / 365 * (doy - 1 + (hr - 12) / 24)
    eq = 229.18 * (0.000075 + 0.001868 * math.cos(g) - 0.032077 * math.sin(g) - 0.014615 * math.cos(2 * g) - 0.040849 * math.sin(2 * g))
    dec = 0.006918 - 0.399912 * math.cos(g) + 0.070257 * math.sin(g) - 0.006758 * math.cos(2 * g) + 0.000907 * math.sin(2 * g) - 0.002697 * math.cos(3 * g) + 0.00148 * math.sin(3 * g)
    ha = math.radians((hr * 60 + eq + 4 * lon) / 4 - 180)
    la = math.radians(lat)
    cz = math.sin(la) * math.sin(dec) + math.cos(la) * math.cos(dec) * math.cos(ha)
    z = math.acos(cz)
    az = math.degrees(math.atan2(math.sin(ha), math.cos(ha) * math.sin(la) - math.tan(dec) * math.cos(la))) + 180
    return math.degrees(z), az % 360


def noon_zenith(lat, doy):
    g = 2 * math.pi / 365 * (doy - 1)
    dec = 0.006918 - 0.399912 * math.cos(g) + 0.070257 * math.sin(g) - 0.006758 * math.cos(2 * g) + 0.000907 * math.sin(2 * g)
    return abs(lat - math.degrees(dec))


def dem_points(box, step=90.0):
    """Points on a step-m grid over box: lat, lon, elevation, unit normal (east, north, up)."""
    import rasterio
    from pyproj import Transformer
    utm = Transformer.from_crs(4326, 26912, always_xy=True)
    x0, y0 = utm.transform(box[2], box[0])
    x1, y1 = utm.transform(box[3], box[1])
    xs, ys = np.meshgrid(np.arange(x0, x1, step), np.arange(y0, y1, step))
    inv = Transformer.from_crs(26912, 4326, always_xy=True)
    with rasterio.open(DEM) as r:
        tr = Transformer.from_crs(26912, r.crs, always_xy=True)

        def h(dx, dy):
            X, Y = tr.transform((xs + dx).ravel(), (ys + dy).ravel())
            return np.array([v[0] for v in r.sample(zip(X, Y))], float).reshape(xs.shape)
        z, he, hw, hn, hs = h(0, 0), h(45, 0), h(-45, 0), h(0, 45), h(0, -45)
    ge, gn = (he - hw) / 90.0, (hn - hs) / 90.0
    nrm = np.stack([-ge, -gn, np.ones_like(ge)], -1)
    nrm /= np.linalg.norm(nrm, axis=-1, keepdims=True)
    lon, lat = inv.transform(xs.ravel(), ys.ravel())
    return np.array(lat).reshape(xs.shape), np.array(lon).reshape(xs.shape), xs, ys, z, nrm


# ---------------------------------------------------------------- july
def july():
    from hls_fetch import BAD_BITS, BANDS, FILL, TOKEN, search
    import rasterio
    from rasterio.windows import from_bounds
    from pyproj import Transformer
    years = (2019, 2020, 2021, 2022, 2023)
    for name, (box, _, _) in REGIONS.items():
        lat, lon, xs, ys, z, nrm = dem_points(box, 30.0)
        keep = (z >= ZBAND[0]) & (z <= ZBAND[1])
        bb = [box[2], box[0], box[3], box[1]]
        stacks = {"june": [], "july": []}
        for y in years:
            for win, (d0, d1) in (("june", ("06-10", "07-03")), ("july", ("07-04", "07-20"))):
                import hls_fetch
                hls_fetch.WINDOW = (d0, d1)
                for it in search(bb, y):
                    if it["properties"].get("eo:cloud_cover", 0) > 60:
                        continue
                    coll = it["collection"]
                    b = BANDS[coll]
                    try:
                        arrs = []
                        for band in (b[2], b[1], b[0], "Fmask"):
                            href = it["assets"][band]["href"] + "?" + TOKEN.get()
                            with rasterio.open(href) as d:
                                t = Transformer.from_crs(26912, d.crs, always_xy=True)
                                X, Y = t.transform(xs[keep], ys[keep])
                                c, r_ = ~d.transform * (np.asarray(X), np.asarray(Y))
                                c, r_ = np.floor(c).astype(int), np.floor(r_).astype(int)
                                inb = (c >= 0) & (r_ >= 0) & (c < d.width) & (r_ < d.height)
                                if not inb.any():
                                    raise ValueError("outside")
                                win_ = rasterio.windows.Window(c[inb].min(), r_[inb].min(), c[inb].max() - c[inb].min() + 1, r_[inb].max() - r_[inb].min() + 1)
                                a = d.read(1, window=win_)
                                v = np.full(len(c), FILL, np.int32)
                                v[inb] = a[r_[inb] - r_[inb].min(), c[inb] - c[inb].min()]
                                arrs.append(v)
                    except ValueError:
                        continue
                    rgb = np.stack(arrs[:3], -1).astype(float)
                    fm = arrs[3]
                    good = (rgb > 0).all(-1) & (rgb != FILL).all(-1) & ((fm & BAD_BITS) == 0) & (((fm >> 6) & 3) < 3) & (fm != 255)
                    rgb[~good] = np.nan
                    stacks[win].append(rgb / 1e4)
        rec = {"study": "july", "region": name, "pixels": int(keep.sum())}
        med = {}
        for win, s in stacks.items():
            if not s:
                continue
            S = np.stack(s)
            med[win] = np.nanmedian(S, axis=0)
            rec[f"{win}_scenes"] = len(s)
            rec[f"{win}_clear_median"] = float(np.median(np.isfinite(S[..., 0]).sum(0)))
        if len(med) == 2:
            ok = np.isfinite(med["june"][:, 0]) & np.isfinite(med["july"][:, 0])
            a, b = med["june"][ok].mean(0), med["july"][ok].mean(0)
            rec.update({"june_rgb": a.round(4).tolist(), "july_rgb": b.round(4).tolist(), "july_over_june": (b / a).round(3).tolist(),
                        "june_r_over_g": round(float(a[0] / a[1]), 3), "july_r_over_g": round(float(b[0] / b[1]), 3), "pixels_both": int(ok.sum())})
        save(rec)


# ---------------------------------------------------------------- brdf
def k_vol(sz, vz, ra):
    ph = np.arccos(np.clip(np.cos(sz) * np.cos(vz) + np.sin(sz) * np.sin(vz) * np.cos(ra), -1, 1))
    return ((np.pi / 2 - ph) * np.cos(ph) + np.sin(ph)) / (np.cos(sz) + np.cos(vz)) - np.pi / 4


def k_geo(sz, vz, ra, br=1.0, hb=2.0):
    t1, t2 = np.arctan(br * np.tan(sz)), np.arctan(br * np.tan(vz))
    cp = np.cos(t1) * np.cos(t2) + np.sin(t1) * np.sin(t2) * np.cos(ra)
    D = np.sqrt(np.maximum(np.tan(t1) ** 2 + np.tan(t2) ** 2 - 2 * np.tan(t1) * np.tan(t2) * np.cos(ra), 0))
    s1, s2 = 1 / np.cos(t1), 1 / np.cos(t2)
    cost = np.clip(hb * np.sqrt(D ** 2 + (np.tan(t1) * np.tan(t2) * np.sin(ra)) ** 2) / (s1 + s2), -1, 1)
    t = np.arccos(cost)
    O = (t - np.sin(t) * cost) * (s1 + s2) / np.pi
    return O - s1 - s2 + 0.5 * (1 + cp) * s1 * s2


def brdf():
    """MCD43A1 is not on the Planetary Computer and LP DAAC needs an Earthdata login, so the
    directional factor is evaluated with (a) NEON REDB's measured FlexBRDF kernel weights for
    these canopies (hytools Ross-Thick plus Li-Sparse, b/r 10, h/b 2; fitted over the flight's
    sun zenith range and view angles within about 17 deg, so the view dependence is weakly
    constrained) and (b) a bracket of generic vegetation shapes in MODIS form (b/r 1, h/b 2),
    f_vol/f_iso and f_geo/f_iso as given. Ratio = R(local sun, local view) / R(noon sun, nadir)."""
    coeffs = json.load(open(os.environ.get("NEON_BRDF", "/dev/shm/rock1t/brdf_coeffs.json")))
    wl = np.load(os.environ.get("NEON_WL", "/dev/shm/rock1t/wl.npy"))
    shapes = [("generic vol 0.3 geo 0.1", 0.3, 0.1), ("generic vol 0.6 geo 0.15", 0.6, 0.15), ("generic vol 0.9 geo 0.25", 0.9, 0.25)]
    from pyproj import Transformer
    for name, (box, (vlat, vlon, vz_m), utc) in REGIONS.items():
        lat, lon, xs, ys, z, nrm = dem_points(box, 90.0)
        keep = (z >= ZBAND[0]) & (z <= ZBAND[1])
        szd, sad = sun(float(np.mean(box[:2])), float(np.mean(box[2:])), utc)
        sz0 = noon_zenith(float(np.mean(box[:2])), time.strptime(utc, "%Y-%m-%dT%H:%M").tm_yday)
        s = np.array([math.sin(math.radians(szd)) * math.sin(math.radians(sad)), math.sin(math.radians(szd)) * math.cos(math.radians(sad)), math.cos(math.radians(szd))])
        vx, vy = Transformer.from_crs(4326, 26912, always_xy=True).transform(vlon, vlat)
        v = np.stack([vx - xs, vy - ys, vz_m - z], -1)
        v /= np.linalg.norm(v, axis=-1, keepdims=True)
        cs, cv = (nrm * s).sum(-1), (nrm * v).sum(-1)
        sp, vp = s - cs[..., None] * nrm, v - cv[..., None] * nrm
        ra = np.arccos(np.clip((sp * vp).sum(-1) / np.maximum(np.linalg.norm(sp, axis=-1) * np.linalg.norm(vp, axis=-1), 1e-9), -1, 1))
        lit = keep & (cs > 0.05) & (cv > 0.05)
        szl, vzl = np.arccos(np.clip(cs, -1, 1)), np.minimum(np.arccos(np.clip(cv, -1, 1)), np.radians(75))
        rec = {"study": "brdf", "region": name, "utc": utc, "sun_zenith": round(szd, 1), "sun_azimuth": round(sad, 1),
               "noon_zenith": round(sz0, 1), "points_1500_2500": int(keep.sum()), "points_lit_and_seen": int(lit.sum()),
               "local_sun_zenith_p10_50_90": np.degrees(np.percentile(szl[lit], [10, 50, 90])).round(1).tolist(),
               "local_view_zenith_p10_50_90": np.degrees(np.percentile(np.arccos(np.clip(cv[lit], -1, 1)), [10, 50, 90])).round(1).tolist(),
               "relative_azimuth_p50": round(float(np.degrees(np.median(ra[lit]))), 1)}
        z0 = np.radians(sz0)
        for label, fv, fg in shapes:
            q = (1 + fv * k_vol(szl, vzl, ra) + fg * k_geo(szl, vzl, ra)) / (1 + fv * k_vol(z0, 0.0, 0.0) + fg * k_geo(z0, 0.0, 0.0))
            rec[label] = np.percentile(q[lit], [10, 50, 90]).round(3).tolist()
        c = coeffs["coeffs"]
        nb = len(coeffs["bins"])
        for bname, (lo, hi) in (("R", (620, 670)), ("G", (545, 565)), ("B", (459, 479))):
            ks = [k for k in c if lo <= wl[int(k)] <= hi]
            for blabel, bins in (("open (NDVI bins 1-4)", range(0, 4)), ("canopy (NDVI bins 12-19)", range(11, nb))):
                qs = []
                for k in ks:
                    for bi in bins:
                        fvol, fgeo, fiso = c[k][bi]
                        qs.append((fiso + fvol * k_vol(szl[lit], vzl[lit], ra[lit]) + fgeo * k_geo(szl[lit], vzl[lit], ra[lit], 10.0, 2.0))
                                  / (fiso + fvol * k_vol(z0, 0.0, 0.0) + fgeo * k_geo(z0, 0.0, 0.0, 10.0, 2.0)))
                q = np.mean(qs, axis=0)
                rec[f"NEON {bname} {blabel}"] = np.percentile(q, [10, 50, 90]).round(3).tolist()
        save(rec)

if __name__ == "__main__":
    {"july": july, "brdf": brdf}[sys.argv[1]]()
