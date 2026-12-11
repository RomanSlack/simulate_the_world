"""Anonymous reader for Google's ARCO-ERA5 public Zarr store (no account, no credentials).

Source: gs://gcp-public-data-arco-era5/ar/full_37-1h-0p25deg-chunk-1.zarr-v3, read over plain
HTTPS from storage.googleapis.com. Every array is chunked one time step per chunk, so a chunk is
one global 0.25 deg field (721 x 1440), or 37 x 721 x 1440 for pressure-level variables.
Latitude runs 90 to -90, longitude 0 to 359.75 (both checked in `grid()`).

Chunks are decoded with numcodecs Blosc (the store's compressor). Raw chunk bytes can be
cached under a directory so reruns never refetch, and every fetch returns the sha256 of the
compressed bytes for the manifest.
"""
from __future__ import annotations

import hashlib
import os
import time
import urllib.request
from datetime import datetime, timezone

import numpy as np
from numcodecs import Blosc

STORE = "https://storage.googleapis.com/gcp-public-data-arco-era5/ar/full_37-1h-0p25deg-chunk-1.zarr-v3"
STORE_ID = "gs://gcp-public-data-arco-era5/ar/full_37-1h-0p25deg-chunk-1.zarr-v3"
# Time index 0 is 1900-01-01T00 ("hours since 1900-01-01", time[0] = 0; fields before 1940 are
# empty). An earlier version assumed 1940 and silently read dates 40 years early (caught by the
# ISCCP baseline: ERA5 correlated no better with same-day satellite cover than with the day
# before). `time_index` now checks the store's own time coordinate.
EPOCH = datetime(1900, 1, 1, tzinfo=timezone.utc)
TIME_CHUNK = 67706  # values per chunk of the `time` coordinate array
NLAT, NLON = 721, 1440
LEVELS_HPA = np.array([1, 2, 3, 5, 7, 10, 20, 30, 50, 70, 100, 125, 150, 175, 200, 225, 250, 300,
                       350, 400, 450, 500, 550, 600, 650, 700, 750, 775, 800, 825, 850, 875, 900,
                       925, 950, 975, 1000], dtype=np.float64)
PRESSURE_LEVEL_VARS = {"fraction_of_cloud_cover", "specific_cloud_liquid_water_content",
                       "specific_cloud_ice_water_content", "geopotential", "u_component_of_wind",
                       "v_component_of_wind", "temperature", "specific_humidity"}
_BLOSC = Blosc()


_TIME_CHUNKS: dict[int, np.ndarray] = {}


def time_index(dt: datetime) -> int:
    """Index along the store's time axis, verified against the time coordinate itself."""
    if dt.tzinfo is None:
        dt = dt.replace(tzinfo=timezone.utc)
    t = int((dt - EPOCH).total_seconds() // 3600)
    c, o = divmod(t, TIME_CHUNK)
    if c not in _TIME_CHUNKS:
        _TIME_CHUNKS[c] = np.frombuffer(_BLOSC.decode(_get(f"{STORE}/time/{c}")), dtype="<i8")
    assert int(_TIME_CHUNKS[c][o]) == t, (dt, t, int(_TIME_CHUNKS[c][o]))
    return t


def _get(url: str, tries: int = 6) -> bytes:
    for k in range(tries):
        try:
            with urllib.request.urlopen(url, timeout=300) as r:
                return r.read()
        except Exception:  # network hiccup: back off and retry
            if k == tries - 1:
                raise
            time.sleep(2.0 * (k + 1))
    raise RuntimeError("unreachable")


def fetch_raw(var: str, t: int, cache_dir: str | None = None) -> bytes:
    """Compressed chunk bytes for variable `var` at time index `t` (cached if cache_dir)."""
    key = f"{var}/{t}.0.0.0" if var in PRESSURE_LEVEL_VARS else f"{var}/{t}.0.0"
    if cache_dir:
        path = os.path.join(cache_dir, key.replace("/", "__"))
        if os.path.exists(path):
            with open(path, "rb") as f:
                return f.read()
    data = _get(f"{STORE}/{key}")
    if cache_dir:
        os.makedirs(cache_dir, exist_ok=True)
        tmp = path + ".part"
        with open(tmp, "wb") as f:
            f.write(data)
        os.replace(tmp, path)
    return data


def decode(var: str, raw: bytes) -> np.ndarray:
    shape = (37, NLAT, NLON) if var in PRESSURE_LEVEL_VARS else (NLAT, NLON)
    return np.frombuffer(_BLOSC.decode(raw), dtype="<f4").reshape(shape)


def fetch(var: str, t: int, cache_dir: str | None = None) -> tuple[np.ndarray, str, int]:
    """(field, sha256 of compressed bytes, compressed size)."""
    raw = fetch_raw(var, t, cache_dir)
    return decode(var, raw), hashlib.sha256(raw).hexdigest(), len(raw)


def grid() -> tuple[np.ndarray, np.ndarray]:
    lat = np.frombuffer(_BLOSC.decode(_get(f"{STORE}/latitude/0")), dtype="<f4").astype(np.float64)
    lon = np.frombuffer(_BLOSC.decode(_get(f"{STORE}/longitude/0")), dtype="<f4").astype(np.float64)
    assert lat.shape == (NLAT,) and abs(lat[0] - 90) < 1e-6 and abs(lat[-1] + 90) < 1e-6
    assert lon.shape == (NLON,) and abs(lon[0]) < 1e-6 and abs(lon[-1] - 359.75) < 1e-6
    lev = np.frombuffer(_BLOSC.decode(_get(f"{STORE}/level/0")), dtype="<i8")
    assert np.array_equal(lev.astype(np.float64), LEVELS_HPA), lev
    return lat, lon


def cell_area_weights(lat: np.ndarray) -> np.ndarray:
    """Relative area of each 0.25 deg row (sphere); pole rows are half cells."""
    half = 0.125
    top = np.clip(lat + half, -90, 90)
    bot = np.clip(lat - half, -90, 90)
    return np.sin(np.radians(top)) - np.sin(np.radians(bot))
