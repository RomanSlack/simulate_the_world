"""Build the snow-ice field for one world instant, fit and score it against MODIS.

    /data/stw/.venv/bin/python -I pipeline/run.py snow.build 2026-12-07T20:30
    /data/stw/.venv/bin/python -I pipeline/run.py snow.build 2012-06-25T21:00 20261207T2030
      (second form: reuse the parameters fitted for another instant; every cell is held out)

Inputs (all fetched by snow.snodas, snow.modis and snow.ims first):
  SNODAS windows for the day of the instant and the next (06 UTC each), linearly
  interpolated to the instant; snowfall history for snow age.
  MODIS MYD10A1 / MOD10A1 gridded FSC on the same days: the measured cover map, used to fit
  three parameters on one half of a 20-cell checkerboard and scored on the other half, and
  on other days and the other sensor (held out).
  IMS 4 km (G02156) for the Northern Hemisphere outside the region box.
  Canopy: ecology's placeholder tree cover (layers/ecology/data/community_ids.csv,
  cover_tree_q16) over LANDFIRE BpS (derived/ecology/aoi/region_bps.tif); 0 where unknown.

Model (per 1/120 deg cell):
  f_ground = tanh(d / (z_f (rho / 100)^m)),  rho = SWE / d (kg m^-3)   Niu and Yang 2007 form
  f_vis    = f_ground (1 - k canopy)                                  canopy hides ground snow
Outputs ($STW_DATA/derived/snow-ice/field/v1/<YYYYMMDDTHHMM>/):
  region.rgba8   540 x 480 (row 0 = north edge), R f_ground, G 1 - k canopy, B sqrt(d / 4 m),
                 A snow age in quarter days (255 = no snow or older than 63 days)
  global.r8      7200 x 1800, NH 0 to 90 N, 0.05 deg, row 0 = 90 N, col 0 = 180 W: IMS snow share
  meta.json      instant, sources with sha256, box, encodings, fitted parameters, metrics
"""
import datetime as dt
import gzip
import hashlib
import json
import os
import sys
from pathlib import Path

import numpy as np

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
SNODAS = STW / "derived/snow-ice/snodas/v1"
MODIS = STW / "derived/snow-ice/modis10a1/v1"
IMS = STW / "raw/snow/ims"
OUT = STW / "derived/snow-ice/field/v1"
REPO = Path(__file__).resolve().parents[2]
BOX = (38.0, 42.0, -114.0, -109.5)
RES = 1.0 / 120.0
AOI = (40.3, 41.0, -112.3, -111.4)  # the Dive: Salt Lake Valley and the central Wasatch
FRESH_MM = 3.0  # SNODAS 24 h snowfall (SWE) that resets snow age: about 3 cm of new snow


def sha(p):
    return hashlib.sha256(Path(p).read_bytes()).hexdigest()


def snodas(day):
    z = np.load(SNODAS / f"{day:%Y%m%d}.npz")
    f = lambda a: np.where(a < 0, np.nan, a.astype(np.float64))  # noqa: E731
    return f(z["depth_mm"]) / 1000.0, f(z["swe_mm"]), np.nan_to_num(z["snowfall_swe_mm"])


def at_instant(t):
    """SNODAS at 06 UTC of day d0 and d0 + 1 bracketing t, linearly interpolated."""
    d0 = (t - dt.timedelta(hours=6)).date()
    t0 = dt.datetime.combine(d0, dt.time(6), tzinfo=dt.timezone.utc)
    w = (t - t0).total_seconds() / 86400.0
    a, b = snodas(d0), snodas(d0 + dt.timedelta(days=1))
    return (1 - w) * a[0] + w * b[0], (1 - w) * a[1] + w * b[1], d0, w


def snow_age(t, d0, w):
    """Days from the last SNODAS day with >= FRESH_MM snowfall (24 h to 06 UTC) to t."""
    age = np.full((480, 540), np.inf)
    day = d0
    for back in range(64):
        p = SNODAS / f"{day:%Y%m%d}.npz"
        if not p.exists():
            break
        sf = snodas(day)[2]
        hit = (sf >= FRESH_MM) & ~np.isfinite(age)
        # the snowfall ended at 06 UTC of `day`: age = (t - day 06 UTC) less half the window
        age[hit] = back + w
        day -= dt.timedelta(days=1)
    return age


def canopy():
    import csv

    import rasterio
    from rasterio.transform import from_origin
    from rasterio.warp import Resampling, reproject

    lut = np.full(32768, np.nan, np.float32)
    for r in csv.DictReader(open(REPO / "layers/ecology/data/community_ids.csv")):
        for v in filter(None, r["raster_values"].split(";")):
            lut[int(v)] = int(r["cover_tree_q16"]) / 65536.0
    src = STW / "derived/ecology/aoi/region_bps.tif"
    with rasterio.open(src) as ds:
        a = ds.read(1)
        c = np.where((a >= 0) & (a < 32767), lut[np.clip(a, 0, 32767)], np.nan).astype(np.float32)
        dst = np.full((480, 540), np.nan, np.float32)
        reproject(c, dst, src_transform=ds.transform, src_crs=ds.crs, dst_transform=from_origin(BOX[2], BOX[1], RES, RES), dst_crs="EPSG:4326", resampling=Resampling.average, src_nodata=np.nan, dst_nodata=np.nan)
    return dst, {"file": str(src.relative_to(STW)), "sha256": sha(src)}


def model(p, d, swe, c):
    zf, m, k = p
    rho = np.where(d > 1e-3, swe / np.maximum(d, 1e-3), 100.0)
    f = np.tanh(np.nan_to_num(d) / (abs(zf) * np.clip(rho / 100.0, 0.5, 6.0) ** m))
    return f, 1.0 - np.clip(k, 0.0, 1.0) * np.nan_to_num(c)


def score(pred, truth):
    e = pred - truth
    return {"n": int(e.size), "mae": round(float(np.abs(e).mean()), 4), "rmse": round(float(np.sqrt((e * e).mean())), 4), "bias": round(float(e.mean()), 4), "binary_agree": round(float(((pred > 0.5) == (truth > 0.5)).mean()), 4), "measured_mean": round(float(truth.mean()), 4), "model_mean": round(float(pred.mean()), 4)}


def modis(day, plat):
    p = MODIS / f"{plat}_{day:%Y%m%d}.npz"
    return np.load(p) if p.exists() else None


def ims_path(day, res_km):
    """IMS GeoTIFF for a day: v1.3 .tif.gz (2014 on) or v1.2 .zip (older); None if absent."""
    stem = f"ims{day:%Y}{day.timetuple().tm_yday:03d}_{res_km}km_GIS_"
    for p in sorted(IMS.glob(stem + "*")):
        if p.name.endswith(".tif.gz"):
            return p, f"/vsigzip/{p}"
        if p.name.endswith(".zip"):
            return p, f"/vsizip/{p}/{p.name[:-4]}.tif"
    return None, None


def ims_global(day):
    import rasterio
    from rasterio.transform import from_origin
    from rasterio.warp import Resampling, reproject

    src, vsi = ims_path(day, 4)
    with rasterio.open(vsi) as ds:
        a = ds.read(1)
        snow = np.where(a == 0, np.nan, (a == 4).astype(np.float32))
        dst = np.full((1800, 7200), np.nan, np.float32)
        reproject(snow, dst, src_transform=ds.transform, src_crs=ds.crs, dst_transform=from_origin(-180.0, 90.0, 0.05, 0.05), dst_crs="EPSG:4326", resampling=Resampling.average, src_nodata=np.nan, dst_nodata=np.nan)
    return np.nan_to_num(dst), {"file": str(src.relative_to(STW)), "sha256": sha(src)}


def ims_region(day, res_km):
    """IMS snow share on the region grid (held-out independent product)."""
    import rasterio
    from rasterio.transform import from_origin
    from rasterio.warp import Resampling, reproject

    src, vsi = ims_path(day, res_km)
    if src is None:
        return None
    with rasterio.open(vsi) as ds:
        a = ds.read(1)
        snow = np.where(a == 0, np.nan, (a == 4).astype(np.float32))
        dst = np.full((480, 540), np.nan, np.float32)
        reproject(snow, dst, src_transform=ds.transform, src_crs=ds.crs, dst_transform=from_origin(BOX[2], BOX[1], RES, RES), dst_crs="EPSG:4326", resampling=Resampling.nearest, src_nodata=np.nan, dst_nodata=np.nan)
    return dst


def main(instant, params_from=None):
    from scipy.optimize import minimize

    t = dt.datetime.fromisoformat(instant).replace(tzinfo=dt.timezone.utc)
    d, swe, d0, w = at_instant(t)
    age = snow_age(t, d0, w)
    can, can_src = canopy()
    lat = BOX[1] - (np.arange(480) + 0.5) * RES
    lon = BOX[2] + (np.arange(540) + 0.5) * RES
    aoi = ((lat > AOI[0]) & (lat < AOI[1]))[:, None] & ((lon > AOI[2]) & (lon < AOI[3]))[None, :]

    # Fit on the day of the instant, the sensor that passed nearest to it (Aqua 13:30 local).
    plat = "MYD"
    m = modis(t.date(), plat)
    ok = (m["valid"] > 0.9) & np.isfinite(d) & np.isfinite(can)
    ii = np.argwhere(np.ones_like(ok))
    cb = (((ii[:, 0] // 20) + (ii[:, 1] // 20)) % 2 == 0).reshape(ok.shape)
    train, test = ok & cb, ok & ~cb

    def loss(p):
        f, v = model(p, d[train], swe[train], can[train])
        return float(np.mean((f * v - m["fsc"][train]) ** 2))

    if params_from:
        # Too little snow on this date to fit (summer): reuse another instant's fit, so every
        # cell here is held out.
        fp = json.loads((OUT / params_from / "meta.json").read_text())["metrics"]["fit_params"]
        p = [fp["z_f_m"], fp["m"], fp["k_canopy"]]
        test = ok
    else:
        r = minimize(loss, [0.05, 1.0, 0.4], method="Nelder-Mead", options={"xatol": 1e-5, "fatol": 1e-8})
        p = [abs(float(r.x[0])), float(r.x[1]), float(np.clip(r.x[2], 0, 1))]
    f, v = model(p, d, swe, can)
    vis = f * v
    metrics = {"fit_params": {"z_f_m": round(p[0], 5), "m": round(p[1], 4), "k_canopy": round(p[2], 4)}, "fit_from": params_from or "this instant (train half)"}
    metrics[f"{plat}_{t:%Y%m%d}_heldout_half"] = score(vis[test], m["fsc"][test])
    metrics[f"{plat}_{t:%Y%m%d}_heldout_half_aoi"] = score(vis[test & aoi], m["fsc"][test & aoi])
    metrics[f"{plat}_{t:%Y%m%d}_baseline_depth_gt0"] = score((np.nan_to_num(d[test]) > 0).astype(float), m["fsc"][test])
    # Other days and sensors, the model re-evaluated at each day's 13:30 local overpass.
    for back in range(1, 9):
        day = t.date() - dt.timedelta(days=back)
        for pl, hour in (("MOD", 18.5), ("MYD", 20.5)):
            mm = modis(day, pl)
            if mm is None:
                continue
            ti = dt.datetime.combine(day, dt.time(0), tzinfo=dt.timezone.utc) + dt.timedelta(hours=hour)
            try:
                dd, ss, _, _ = at_instant(ti)
            except FileNotFoundError:
                continue
            ff, vv = model(p, dd, ss, can)
            okd = (mm["valid"] > 0.9) & np.isfinite(dd) & np.isfinite(can)
            if okd.sum() < 2000:
                continue
            metrics[f"{pl}_{day:%Y%m%d}_heldout_day"] = score((ff * vv)[okd], mm["fsc"][okd])
    # Sensor floor: Terra vs Aqua on the same day (both clear).
    for back in range(0, 12):
        day = t.date() - dt.timedelta(days=back)
        a, b = modis(day, "MOD"), modis(day, "MYD")
        if a is None or b is None:
            continue
        okd = (a["valid"] > 0.9) & (b["valid"] > 0.9)
        if okd.sum() > 20000:
            metrics[f"sensor_floor_MOD_vs_MYD_{day:%Y%m%d}"] = score(a["fsc"][okd], b["fsc"][okd])
    # Independent held-out product: IMS 1 km (binary, analyst blend of many sensors).
    ims1 = ims_region(t.date(), 1)
    if ims1 is not None:
        oki = np.isfinite(ims1) & np.isfinite(d)
        metrics[f"IMS1km_{t:%Y%m%d}_binary_vs_f_ground"] = score(f[oki], ims1[oki])
        metrics[f"IMS1km_{t:%Y%m%d}_binary_vs_f_ground_aoi"] = score(f[oki & aoi], ims1[oki & aoi])

    g, g_src = ims_global(t.date())
    # Box-edge agreement IMS 4 km vs the region field (rule 4 at the handoff).
    gi = ((90.0 - lat) / 0.05).astype(int)
    gj = ((lon + 180.0) / 0.05).astype(int)
    g_on_region = g[gi[:, None], gj[None, :]]
    edge = np.zeros((480, 540), bool)
    edge[:12, :] = edge[-12:, :] = True
    edge[:, :12] = edge[:, -12:] = True
    metrics["box_edge_ims4km_vs_f_vis"] = score(vis[edge & np.isfinite(d)], g_on_region[edge & np.isfinite(d)])

    # Encode.
    out = OUT / f"{t:%Y%m%dT%H%M}"
    out.mkdir(parents=True, exist_ok=True)
    q = lambda x: np.clip(np.round(np.nan_to_num(x) * 255.0), 0, 255).astype(np.uint8)  # noqa: E731
    age_q = np.where(np.isfinite(age) & (f > 0.0), np.clip(np.round(age * 4.0), 0, 254), 255).astype(np.uint8)
    rgba = np.stack([q(f), q(v), q(np.sqrt(np.clip(np.nan_to_num(d) / 4.0, 0, 1))), age_q], axis=-1)
    (out / "region.rgba8").write_bytes(rgba.tobytes())
    (out / "global.r8").write_bytes(q(g).tobytes())
    srcs = {"snodas": [str((STW / "raw/snow/snodas" / f"SNODAS_{x:%Y%m%d}.tar").relative_to(STW)) for x in (d0, d0 + dt.timedelta(days=1))], "modis_fit": f"{plat}_{t:%Y%m%d}", "ims_global": g_src, "canopy": can_src}
    meta = {
        "format": "stw-snow-field/1",
        "instant_utc": t.strftime("%Y-%m-%dT%H:%MZ"),
        "snodas_weight_next_day": round(w, 4),
        "region": {"file": "region.rgba8", "box_lat_lat_lon_lon": BOX, "res_deg": RES, "width": 540, "height": 480, "row0": "north", "encoding": "R f_ground, G 1 - k canopy, B sqrt(depth / 4 m), A age quarter days (255 none)", "sha256": sha(out / "region.rgba8")},
        "global": {"file": "global.r8", "lat0": 0.0, "lat1": 90.0, "lon0": -180.0, "res_deg": 0.05, "width": 7200, "height": 1800, "row0": "north", "encoding": "IMS snow share 0..255", "sha256": sha(out / "global.r8")},
        "sources": srcs,
        "licences": {"SNODAS (G02158)": "public domain, NOAA NOHRSC 2004, doi:10.7265/N5TB14TC", "IMS (G02156)": "public domain, US National Ice Center 2008 updated daily, doi:10.7265/N52R3PMC", "MODIS MOD10A1/MYD10A1 v61": "public domain (NASA data use policy), Hall and Riggs 2021, doi:10.5067/MODIS/MYD10A1.061", "LANDFIRE BpS (via ecology)": "public domain (USGS/USFS)"},
        "metrics": metrics,
    }
    (out / "meta.json").write_text(json.dumps(meta, indent=1))
    print(json.dumps(metrics, indent=1))
    print("wrote", out)


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else None)
