"""Cut the AOI out of every raster ecology-0003 needs, all on the LANDFIRE 30 m Albers grid.

Outputs in $STW_DATA/derived/ecology/aoi/ (GeoTIFF, same grid, same shape):
  bps.tif     LANDFIRE LF2016 Remap BpS (= LF 2020 and LF 2023 CONUS BpS), int16 VALUE
  nlcd.tif    NLCD 2021 land cover (evaluation only: the developed/cultivated check)
  mukey.tif   gNATSGO map unit key (10 m source, nearest to 30 m), int32
  region_bps.tif  BpS over REGION (wider box) for placing FIA and AIM plots
  elev.tif    USGS 3DEP 1/3 arc-second DEM, bilinear to the grid, metres NAVD88
Raw windows are recorded in $STW_DATA/raw/ecology/manifest.jsonl.

    python -I layers/ecology/tools/clip_rasters.py
"""
import sys
from pathlib import Path

import numpy as np
import rasterio
from rasterio.transform import from_origin
from rasterio.warp import Resampling, reproject, transform_bounds

sys.path.insert(0, str(Path(__file__).resolve().parent))
import requests  # noqa: E402
from common import AOI, DERIVED, ECO_RAW, fetch, record  # noqa: E402

BPS_ZIP = "zip:///data/stw/raw/landfire/lf2016_bps/LF2016_BPS_CONUS.zip!LF2016_BPS_CONUS/Tif/LF2016_BPS_CONUS.tif"
OUT = DERIVED / "aoi"
NLCD_WCS = ("https://www.mrlc.gov/geoserver/mrlc_download/wcs?service=WCS&version=2.0.1&request=GetCoverage"
            "&coverageid=mrlc_download__NLCD_2021_Land_Cover_L48&format=image/geotiff"
            "&subset=X({x0},{x1})&subset=Y({y0},{y1})")
PC_STAC = "https://planetarycomputer.microsoft.com/api/stac/v1/search"
PC_TOKEN = "https://planetarycomputer.microsoft.com/api/sas/v1/token/soils/gnatsgo"
DEM_COG = "https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/13/TIFF/current/{t}/USGS_13_{t}.tif"


# Wider region for placing FIA and AIM plots on BpS (plots inside the AOI alone are too few)
REGION = (-113.6, 39.3, -110.5, 41.9)


def grid(box=AOI):
    with rasterio.open(BPS_ZIP) as s:
        crs, t = s.crs, s.transform
        x0, y0, x1, y1 = transform_bounds("EPSG:4326", crs, *box, densify_pts=101)
        c0 = int(np.floor((x0 - t.c) / 30.0))
        c1 = int(np.ceil((x1 - t.c) / 30.0))
        r0 = int(np.floor((t.f - y1) / 30.0))
        r1 = int(np.ceil((t.f - y0) / 30.0))
        win = rasterio.windows.Window(c0, r0, c1 - c0, r1 - r0)
        tr = from_origin(t.c + 30.0 * c0, t.f - 30.0 * r0, 30.0, 30.0)
        return crs, tr, win, s


def write(path, arr, crs, tr, nodata):
    prof = dict(driver="GTiff", height=arr.shape[0], width=arr.shape[1], count=1, dtype=arr.dtype,
                crs=crs, transform=tr, nodata=nodata, compress="deflate", tiled=True)
    tmp = Path(str(path) + ".part")
    with rasterio.open(tmp, "w", **prof) as d:
        d.write(arr, 1)
    tmp.replace(path)


def warp_to(src_path, crs, tr, shape, resampling, dtype, nodata):
    out = np.full(shape, nodata, dtype=dtype)
    with rasterio.open(src_path) as s:
        reproject(rasterio.band(s, 1), out, dst_transform=tr, dst_crs=crs, dst_nodata=nodata,
                  resampling=resampling)
    return out


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    with rasterio.open(BPS_ZIP) as s:
        crs, tr, win, _ = grid()
        shape = (int(win.height), int(win.width))
        if not (OUT / "bps.tif").exists():
            bps = s.read(1, window=win)
            write(OUT / "bps.tif", bps, crs, tr, s.nodata)
    x0, y1 = tr.c, tr.f
    x1, y0 = x0 + 30.0 * shape[1], y1 - 30.0 * shape[0]
    print("grid", shape, (x0, y0, x1, y1))

    # NLCD 2021 (MRLC WCS, native Albers 30 m grid aligned with LANDFIRE)
    raw = fetch(NLCD_WCS.format(x0=x0, x1=x1, y0=y0, y1=y1), ECO_RAW / "nlcd" / "nlcd2021_aoi.tif",
                source="NLCD 2021 Land Cover L48 (MRLC WCS)", license_class="pd")
    if not (OUT / "nlcd.tif").exists():
        a = warp_to(ECO_RAW / "nlcd" / "nlcd2021_aoi.tif", crs, tr, shape, Resampling.nearest, np.uint8, 0)
        write(OUT / "nlcd.tif", a, crs, tr, 0)

    # gNATSGO mukey, 10 m COG tiles (July 2020 build) on Microsoft Planetary Computer, CC0-1.0.
    # Windows are read over HTTP, saved raw (one file per tile), then nearest-resampled to the grid.
    mk_dir = ECO_RAW / "gnatsgo"
    mk_dir.mkdir(parents=True, exist_ok=True)
    items = requests.post(PC_STAC, json={"collections": ["gnatsgo-rasters"], "bbox": list(AOI), "limit": 20},
                          timeout=60).json()["features"]
    token = requests.get(PC_TOKEN, timeout=60).json()["token"]
    parts = []
    for it in items:
        href = it["assets"]["mukey"]["href"]
        p = mk_dir / f"mukey_{it['id']}_aoi.tif"
        parts.append(p)
        if p.exists():
            continue
        with rasterio.open(f"/vsicurl/{href}?{token}") as s:
            w = rasterio.windows.from_bounds(x0, y0, x1, y1, s.transform).round_offsets().round_lengths()
            full = rasterio.windows.Window(0, 0, s.width, s.height)
            if not rasterio.windows.intersect([w, full]):
                parts.remove(p)
                continue
            w = w.intersection(full)
            a = s.read(1, window=w)
            write(p, a, s.crs, s.window_transform(w), s.nodata)
        record(href, p, source="NRCS gNATSGO July 2020 mukey (Planetary Computer gnatsgo-rasters)",
               license_class="pd", note="collection licence CC0-1.0; window " + str((x0, y0, x1, y1)))
    if not (OUT / "mukey.tif").exists():
        m = np.zeros(shape, dtype=np.int32)
        for p in parts:
            a = warp_to(p, crs, tr, shape, Resampling.nearest, np.int32, 0)
            m[a > 0] = a[a > 0]
        write(OUT / "mukey.tif", m, crs, tr, 0)

    # 3DEP 1/3 arc-second (public domain), two 1x1 degree tiles cover the AOI
    tiles = []
    for t in ("n41w112", "n41w113"):
        p = ECO_RAW / "3dep13" / f"USGS_13_{t}.tif"
        fetch(DEM_COG.format(t=t), p, source="USGS 3DEP 1/3 arc-second DEM", license_class="pd")
        tiles.append(p)
    if not (OUT / "elev.tif").exists():
        e = np.full(shape, -9999.0, dtype=np.float32)
        for p in tiles:
            part = warp_to(p, crs, tr, shape, Resampling.bilinear, np.float32, -9999.0)
            m = part > -9000
            e[m] = part[m]
        write(OUT / "elev.tif", e, crs, tr, -9999.0)
    if not (OUT / "region_bps.tif").exists():
        rcrs, rtr, rwin, _ = grid(REGION)
        with rasterio.open(BPS_ZIP) as s:
            write(OUT / "region_bps.tif", s.read(1, window=rwin), rcrs, rtr, s.nodata)
    print("done", raw["path"])


if __name__ == "__main__":
    main()
