"""S4 fetch: download every input once into $STW_DATA/raw, skip what is already there.

Each file is written to <name>.part and renamed on completion, so a crash never
leaves a truncated file that looks finished. A manifest (sha256, bytes, url,
license) is rewritten after every file.
"""
import hashlib
import json
import os
import sys
from pathlib import Path

import requests

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
RAW = STW / "raw"

# Tile x43y450 (UTM 12N, E 430-440 km, N 4490-4500 km): mouths of Big and Little
# Cottonwood canyons, Wasatch front foothills up to the Twin Peaks area, and the
# Cottonwood Heights / Sandy valley floor.
LIDAR_TILE = "x43y450"
LIDAR_PROJECT = "UT_StatewideNCentral_2020_A20"
META = "https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/metadata/UT_StatewideNCentral_2020_A20/UT_StatewideNCentral_2_2020/reports"

FILES = [
    {
        "name": "copernicus_glo30/Copernicus_DSM_COG_10_N40_00_W112_00_DEM.tif",
        "url": "https://copernicus-dem-30m.s3.amazonaws.com/Copernicus_DSM_COG_10_N40_00_W112_00_DEM/Copernicus_DSM_COG_10_N40_00_W112_00_DEM.tif",
        "license": "Copernicus DEM licence (free, worldwide, attribution): (c) DLR e.V. 2010-2014 and (c) Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA",
    },
    # Copernicus auxiliary layers: filling mask (which DEM filled TanDEM-X voids), editing mask, metadata.
    *[{"name": f"copernicus_glo30/{f.split('/')[-1]}",
       "url": f"https://copernicus-dem-30m.s3.amazonaws.com/Copernicus_DSM_COG_10_N40_00_W112_00_DEM/{f}",
       "license": "Copernicus DEM licence (see DEM entry)"}
      for f in ("AUXFILES/Copernicus_DSM_COG_10_N40_00_W112_00_FLM.tif",
                "AUXFILES/Copernicus_DSM_COG_10_N40_00_W112_00_EDM.tif",
                "Copernicus_DSM_10_N40_00_W112_00.xml")],
    {
        "name": f"usgs_3dep_1m/USGS_1M_12_{LIDAR_TILE}_{LIDAR_PROJECT}.tif",
        "url": f"https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/1m/Projects/{LIDAR_PROJECT}/TIFF/USGS_1M_12_{LIDAR_TILE}_{LIDAR_PROJECT}.tif",
        "license": "Public domain (USGS 3DEP)",
    },
    # Project reports: the only place the geoid model (GEOID12B) and NAD83 realization are stated.
    {"name": "usgs_3dep_1m/meta/USGS_UT_StatewideNCentral_2_2020_FINAL_DEM_Report.txt",
     "url": f"{META}/USGS_UT_StatewideNCentral_2_2020_FINAL_DEM_Report.txt", "license": "Public domain (USGS 3DEP)"},
    {"name": "usgs_3dep_1m/meta/AGRC2020_QL1_FinalReport.pdf",
     "url": f"{META}/AGRC2020_QL1_FinalReport.pdf", "license": "Public domain (USGS 3DEP)"},
    # Second lidar collection for the same tile: the 2020 QL1 project only covers the mountain
    # side, the 2023 Salt Lake County collection covers the valley floor (NAVD88 via GEOID18).
    {
        "name": f"usgs_3dep_1m/USGS_1M_12_{LIDAR_TILE}_UT_2023SaltLakeCo_C24.tif",
        "url": f"https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/1m/Projects/UT_2023SaltLakeCo_C24/TIFF/USGS_1M_12_{LIDAR_TILE}_UT_2023SaltLakeCo_C24.tif",
        "license": "Public domain (USGS 3DEP)",
    },
    {"name": "usgs_3dep_1m/meta/USGS_UT_2023_SaltLakeCo_1_C24_FINAL_DEM_Report.txt",
     "url": "https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/metadata/UT_2023SaltLakeCo_C24/UT_2023_SaltLakeCo_1_C24/reports/USGS_UT_2023_SaltLakeCo_1_C24_FINAL_DEM_Report.txt",
     "license": "Public domain (USGS 3DEP)"},
    {"name": "usgs_3dep_1m/meta/Salt_Lake_Valley_DEM_Metadata.xml",
     "url": "https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/metadata/UT_2023SaltLakeCo_C24/UT_2023_SaltLakeCo_1_C24/reports/vendor_provided_xml/Salt_Lake_Valley_DEM_Metadata.xml",
     "license": "Public domain (USGS 3DEP)"},
    # PROJ geoid grids (open licence, from the PROJ CDN), stored in $STW_DATA/proj
    {"name": "../proj/us_nga_egm08_25.tif", "url": "https://cdn.proj.org/us_nga_egm08_25.tif", "license": "EGM2008 (NGA), public domain"},
    {"name": "../proj/us_noaa_g2012bu0.tif", "url": "https://cdn.proj.org/us_noaa_g2012bu0.tif", "license": "GEOID12B (NOAA NGS), public domain"},
    {"name": "../proj/us_noaa_g2018u0.tif", "url": "https://cdn.proj.org/us_noaa_g2018u0.tif", "license": "GEOID18 (NOAA NGS), public domain"},
]

# ESA WorldCover 2021 is a 3x3 degree COG. We only need the lidar AOI, so read a
# window over HTTP range requests and save just the crop.
WORLDCOVER_URL = "https://esa-worldcover.s3.eu-central-1.amazonaws.com/v200/2021/map/ESA_WorldCover_10m_2021_v200_N39W114_Map.tif"
WORLDCOVER_OUT = RAW / "esa_worldcover/worldcover2021_aoi_x43y450.tif"
AOI_LONLAT = (-111.86, 40.54, -111.68, 40.67)  # padded bbox of the lidar tile


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def download(url, dest):
    dest.parent.mkdir(parents=True, exist_ok=True)
    part = dest.with_name(dest.name + ".part")
    with requests.get(url, stream=True, timeout=60) as r:
        r.raise_for_status()
        with open(part, "wb") as f:
            for chunk in r.iter_content(1 << 20):
                f.write(chunk)
    part.rename(dest)


def fetch_worldcover():
    if WORLDCOVER_OUT.exists():
        print("skip (exists)", WORLDCOVER_OUT)
        return
    import rasterio
    from rasterio.windows import from_bounds

    print("get window of", WORLDCOVER_URL)
    WORLDCOVER_OUT.parent.mkdir(parents=True, exist_ok=True)
    with rasterio.Env(GDAL_DISABLE_READDIR_ON_OPEN="EMPTY_DIR"):
        with rasterio.open("/vsicurl/" + WORLDCOVER_URL) as src:
            win = from_bounds(*AOI_LONLAT, transform=src.transform).round_offsets().round_lengths()
            data = src.read(1, window=win)
            crs, transform = src.crs, src.window_transform(win)
    part = WORLDCOVER_OUT.with_name(WORLDCOVER_OUT.name + ".part")
    with rasterio.open(part, "w", driver="GTiff", width=data.shape[1], height=data.shape[0], count=1,
                       dtype=data.dtype, crs=crs, transform=transform, compress="deflate") as dst:
        dst.write(data, 1)
    part.rename(WORLDCOVER_OUT)


def main():
    manifest_path = RAW / "s4_manifest.json"
    manifest = json.loads(manifest_path.read_text()) if manifest_path.exists() else {}
    for f in FILES:
        dest = (RAW / f["name"]).resolve()
        if dest.exists():
            print("skip (exists)", dest)
        else:
            print("get", f["url"])
            download(f["url"], dest)
        if str(dest) not in manifest:
            manifest[str(dest)] = {"url": f["url"], "bytes": dest.stat().st_size, "sha256": sha256(dest), "license": f["license"]}
            manifest_path.write_text(json.dumps(manifest, indent=1))
    fetch_worldcover()
    key = str(WORLDCOVER_OUT)
    if key not in manifest:
        manifest[key] = {"url": WORLDCOVER_URL + f" (window {AOI_LONLAT})", "bytes": WORLDCOVER_OUT.stat().st_size,
                         "sha256": sha256(WORLDCOVER_OUT), "license": "ESA WorldCover 2021 v200, CC BY 4.0"}
        manifest_path.write_text(json.dumps(manifest, indent=1))
    total = sum(v["bytes"] for v in manifest.values())
    print(f"done, {len(manifest)} files, {total/1e6:.1f} MB")


if __name__ == "__main__":
    sys.exit(main())
