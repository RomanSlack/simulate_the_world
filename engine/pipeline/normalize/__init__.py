"""Normalize stage: catalogued elevation sources into the world frame (pipeline/README.md,
Normalize; task data-pipeline-0003).

World frame: ITRF2020 at epoch 2020.0, heights above the WGS84 ellipsoid along the geodetic
normal (core-coords proposal). Every transform is built from the catalog item's datum record,
never from the file header. PROJ runs with the network off; every grid must exist under
$STW_DATA/proj or the catalogued path; any missing grid, unknown frame, unknown vertical datum
or non-finite PROJ output raises DatumError (fail closed, no ballpark fallback).

Supported records (anything else raises):
- horizontal_frame "WGS84(G1150)" with crs EPSG:4326 (Copernicus): positions used as world
  positions; the frame and epoch difference to ITRF2020@2020.0 (plate motion of about 2.5 cm/yr
  over ~7 years plus frame offsets of a few cm, so at most about 0.2 m) is recorded in
  `horizontal_residual_m` and not applied (it is 1/400 of a 90 m post).
- horizontal_frame "NAD83(2011)" with a projected crs (EPSG:6341 UTM 12N, EPSG:6340 UTM 11N,
  or EPSG:6318 geographic): time-dependent Helmert "ITRF2020 to NAD83(2011) (1)" (EPSG
  operation, reference epoch 2010.0) evaluated at 2020.0. NAD83(2011) is plate-fixed, so the
  collection year does not matter.
- vertical_datum "EGM2008" (geoid_model EGM2008, the planet-shape 2.5' grid, bicubic) or
  "NAVD88" with geoid_model GEOID12A, GEOID12B or GEOID18 (NOAA PROJ grids).
"""
from pathlib import Path

import numpy as np
import pyproj
from pyproj import Transformer

from .. import PROJ_DIR
from ..geo import egm2008

pyproj.network.set_network_enabled(False)
pyproj.datadir.append_data_dir(str(PROJ_DIR))

WORLD_EPOCH = 2020.0
WORLD_FRAME = "ITRF2020"

GEOID_GRIDS = {
    # PROJ's CDN has no GEOID12A grid. NGS's CONUS binaries g2012au0.bin and g2012bu0.bin are
    # byte-identical (sha256 06d3a210...193d, both fetched 2026-12-10 from
    # geodesy.noaa.gov/PC_PROD), and the PROJ GeoTIFF matches the binary at the posts, so the
    # GEOID12B CONUS grid is GEOID12A over CONUS exactly. Points outside its extent raise.
    "GEOID12A": "us_noaa_g2012bu0.tif",
    "GEOID12B": "us_noaa_g2012bu0.tif",
    "GEOID18": "us_noaa_g2018u0.tif",
}
NAD83_CRS = {"EPSG:6341", "EPSG:6340", "EPSG:6318", "EPSG:6339", "EPSG:6342"}
REQUIRED = ("horizontal_frame", "horizontal_crs", "vertical_datum", "geoid_model",
            "pixel_registration", "sources")


class DatumError(ValueError):
    pass


def check_record(d):
    missing = [k for k in REQUIRED if d.get(k) in (None, "")]
    if missing:
        raise DatumError(f"datum record missing {missing}")
    for k in ("horizontal_frame", "vertical_datum", "geoid_model", "pixel_registration"):
        if not d["sources"].get(k):
            raise DatumError(f"datum record has no source document for {k}")
    hf, vd, gm = d["horizontal_frame"], d["vertical_datum"], d["geoid_model"]
    if hf == "WGS84(G1150)":
        if d["horizontal_crs"] != "EPSG:4326":
            raise DatumError(f"WGS84(G1150) record with crs {d['horizontal_crs']}")
    elif hf == "NAD83(2011)":
        if d["horizontal_crs"] not in NAD83_CRS:
            raise DatumError(f"NAD83(2011) record with unsupported crs {d['horizontal_crs']}")
    else:
        raise DatumError(f"unknown horizontal frame {hf!r}")
    if vd == "EGM2008":
        if gm != "EGM2008":
            raise DatumError(f"EGM2008 heights with geoid model {gm!r}")
    elif vd == "NAVD88":
        if gm not in GEOID_GRIDS:
            raise DatumError(f"NAVD88 with unknown geoid model {gm!r}")
    elif vd == "ellipsoidal":
        if gm != "none":
            raise DatumError("ellipsoidal heights must have geoid_model 'none'")
    else:
        raise DatumError(f"unknown vertical datum {vd!r}")
    if d["pixel_registration"] not in ("point", "area"):
        raise DatumError(f"pixel_registration {d['pixel_registration']!r}")
    return d


def _grid_path(name):
    p = Path(PROJ_DIR) / name
    if not p.exists():
        raise DatumError(f"geoid grid {name} missing under {PROJ_DIR} (network is off by design)")
    return p


_cache = {}


def _geoid_transformer(model):
    key = ("geoid", model)
    if key not in _cache:
        grid = _grid_path(GEOID_GRIDS[model])
        _cache[key] = Transformer.from_pipeline(
            "+proj=pipeline +step +proj=unitconvert +xy_in=deg +xy_out=rad "
            f"+step +proj=vgridshift +grids={grid} +multiplier=1 "
            "+step +proj=unitconvert +xy_in=rad +xy_out=deg")
    return _cache[key]


def geoid_n(model, lat, lon):
    """Geoid undulation (m) of `model` at (lat, lon) degrees in the model's own frame."""
    lat = np.asarray(lat, dtype=np.float64)
    lon = np.asarray(lon, dtype=np.float64)
    if model == "EGM2008":
        return egm2008().n(lat, lon)
    if model not in GEOID_GRIDS:
        raise DatumError(f"unknown geoid model {model!r}")
    z = _geoid_transformer(model).transform(lon, lat, np.zeros_like(lat))[2]
    z = np.asarray(z)
    if not np.all(np.isfinite(z)):
        raise DatumError(f"{model} undefined at {int((~np.isfinite(z)).sum())} points (outside grid)")
    return z


def _nad83_itrf2020():
    key = "nad83_itrf2020"
    if key not in _cache:
        t = Transformer.from_crs("EPSG:6319", "EPSG:9989", always_xy=True, only_best=True)
        desc = t.description
        if "ITRF2020 to NAD83(2011)" not in desc:
            raise DatumError(f"PROJ picked {desc!r} for NAD83(2011) -> ITRF2020")
        _cache[key] = t
    return _cache[key]


def _proj_to_geog(crs):
    key = ("proj", crs)
    if key not in _cache:
        _cache[key] = Transformer.from_crs(crs, "EPSG:6318", always_xy=True, only_best=True)
    return _cache[key]


def _finite(*arrs):
    for a in arrs:
        if not np.all(np.isfinite(a)):
            raise DatumError("PROJ returned non-finite values (missing grid or ballpark op?)")


def to_world(d, x, y, H):
    """Source coordinates (x, y in the record's crs; H source height) -> world
    (lat, lon, h) in degrees and metres."""
    check_record(d)
    x = np.asarray(x, dtype=np.float64)
    y = np.asarray(y, dtype=np.float64)
    H = np.asarray(H, dtype=np.float64)
    if d["horizontal_frame"] == "WGS84(G1150)":
        lon, lat = x, y
        return lat, lon, H + _vertical_n(d, lat, lon)
    if d["horizontal_crs"] == "EPSG:6318":
        lon_n, lat_n = x, y
    else:
        lon_n, lat_n = _proj_to_geog(d["horizontal_crs"]).transform(x, y)
    h_nad = H + _vertical_n(d, lat_n, lon_n)
    t = np.full_like(H, WORLD_EPOCH)
    lon, lat, h, _ = _nad83_itrf2020().transform(lon_n, lat_n, h_nad, t)
    _finite(lon, lat, h)
    return np.asarray(lat), np.asarray(lon), np.asarray(h)


def _vertical_n(d, lat, lon):
    if d["vertical_datum"] == "ellipsoidal":
        return np.zeros_like(np.asarray(lat, dtype=np.float64))
    return geoid_n(d["geoid_model"], lat, lon)


def from_world(d, lat, lon):
    """World (lat, lon) degrees -> (x, y) in the record's crs and dz such that
    h_world = H_source(x, y) + dz. dz is evaluated at height 0; its height dependence is the
    Helmert scale and rotation acting on h (below 1e-7 of h, 0.3 mm at 3,000 m)."""
    check_record(d)
    lat = np.asarray(lat, dtype=np.float64)
    lon = np.asarray(lon, dtype=np.float64)
    if d["horizontal_frame"] == "WGS84(G1150)":
        return lon, lat, _vertical_n(d, lat, lon)
    t = np.full_like(lat, WORLD_EPOCH)
    z0 = np.zeros_like(lat)
    lon_n, lat_n, h_n, _ = _nad83_itrf2020().transform(lon, lat, z0, t, direction="INVERSE")
    _finite(lon_n, lat_n, h_n)
    # h_world = h_nad + (Helmert vertical part); at h_world = 0 the NAD83 height is h_n
    N = _vertical_n(d, lat_n, lon_n)
    dz = N - h_n
    if d["horizontal_crs"] == "EPSG:6318":
        return np.asarray(lon_n), np.asarray(lat_n), dz
    x, y = _proj_to_geog(d["horizontal_crs"]).transform(lon_n, lat_n, direction="INVERSE")
    _finite(x, y)
    return np.asarray(x), np.asarray(y), dz


def vertical_to_world(d, lat, lon):
    """dz for lat/lon post sources whose positions are used as world positions."""
    check_record(d)
    if d["horizontal_frame"] != "WGS84(G1150)":
        raise DatumError("vertical_to_world only applies to geographic WGS84 sources")
    return _vertical_n(d, lat, lon)
