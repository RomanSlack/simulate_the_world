"""Shared helpers for the pipeline studies (roughness spectrum, un-humaning spike).

Data lives under $STW_DATA (default /data/stw); nothing large is written to the repo.
"""
import hashlib
import json
import os
from pathlib import Path

import numpy as np

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
RAW = STW / "raw"
WORK = STW / "studies"
REPO = Path(__file__).resolve().parents[2]
GALLERY = REPO / "gallery/2026-12-10"

# S4's merged 1 m tile x43y450 (2023 SL County where present, else 2020 QL1), NAVD88 heights.
MERGED_1M = STW / "spikes/s4/lidar_x43y450_merged_1m.tif"
LIDAR_2013_1M = RAW / "usgs_3dep_1m/USGS_one_meter_x43y450_UT_Wasatch_L4_2013.tif"
COP = RAW / "copernicus_glo30/Copernicus_DSM_COG_10_N40_00_W112_00_DEM.tif"
WORLDCOVER = RAW / "esa_worldcover/worldcover2021_aoi_x43y450.tif"
UGS_VRT = "https://opentopography.s3.sdsc.edu/raster/UGS_Wasatch/UGS_Wasatch_be.vrt"


def hillshade(z, dx=1.0, dy=None, az=315.0, alt=45.0):
    dy = dx if dy is None else dy
    gy, gx = np.gradient(z, dy, dx)
    slope = np.arctan(np.hypot(gx, gy))
    aspect = np.arctan2(-gx, gy)
    a, h = np.radians(az), np.radians(alt)
    hs = np.sin(h) * np.cos(slope) + np.cos(h) * np.sin(slope) * np.cos(a - aspect)
    return np.clip(np.nan_to_num(hs, nan=0.0), 0, 1)


def slope_deg(z, dx=1.0):
    gy, gx = np.gradient(z, dx, dx)
    return np.degrees(np.arctan(np.hypot(gx, gy)))


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def download(url, dest):
    """Stream to <dest>.part and rename on completion; skip if dest exists."""
    import requests

    dest = Path(dest)
    if dest.exists():
        print("skip (exists)", dest)
        return dest
    dest.parent.mkdir(parents=True, exist_ok=True)
    part = dest.with_name(dest.name + ".part")
    print("get", url)
    with requests.get(url, stream=True, timeout=120) as r:
        r.raise_for_status()
        with open(part, "wb") as f:
            for chunk in r.iter_content(1 << 20):
                f.write(chunk)
    part.rename(dest)
    return dest


def manifest_add(manifest_path, dest, url, license_):
    """Append one entry to a JSON manifest right after each file lands."""
    manifest_path = Path(manifest_path)
    m = json.loads(manifest_path.read_text()) if manifest_path.exists() else {}
    if str(dest) not in m:
        m[str(dest)] = {"url": url, "bytes": Path(dest).stat().st_size, "sha256": sha256(dest), "license": license_}
        manifest_path.write_text(json.dumps(m, indent=1))


def read_utm_window(path, e0, n0, e1, n1, nodata_to_nan=True):
    """Read a UTM-bounded window from a raster (local path or /vsicurl/ URL) as float64."""
    import rasterio
    from rasterio.windows import from_bounds

    with rasterio.Env(GDAL_DISABLE_READDIR_ON_OPEN="EMPTY_DIR", GDAL_HTTP_MAX_RETRY="5", GDAL_HTTP_RETRY_DELAY="2"):
        with rasterio.open(path) as s:
            w = from_bounds(e0, n0, e1, n1, s.transform).round_offsets().round_lengths()
            z = s.read(1, window=w).astype(np.float64)
            nd = s.nodata
            tr = s.window_transform(w)
    if nodata_to_nan:
        if nd is not None:
            z[z == nd] = np.nan
        z[(z < -1000) | (z > 10000)] = np.nan
    return z, tr
