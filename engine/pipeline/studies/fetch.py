"""Fetch inputs for the roughness and un-humaning studies. Resumable: every file is
written to .part and renamed, and recorded in $STW_DATA/raw/studies_manifest.json the
moment it lands; files already present are skipped.

1. USGS 3DEP 1 m tile x43y450 from the 2013 Wasatch L4 collection (the older epoch over the
   Big Cottonwood quarry; same collection as UGRC's 2013-2014 0.5 m lidar).
2. UGS/UGRC 2013-2014 Wasatch Front 0.5 m bare-earth windows, read from OpenTopography's
   public VRT by HTTP range requests (no login), saved as one GeoTIFF per window.
"""
import json
import sys
from pathlib import Path

import numpy as np
import rasterio

from common import RAW, UGS_VRT, download, manifest_add, read_utm_window

MANIFEST = RAW / "studies_manifest.json"

FILES = [
    ("https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/1m/Projects/UT_Wasatch_L4_2013/TIFF/USGS_one_meter_x43y450_UT_Wasatch_L4_2013.tif",
     RAW / "usgs_3dep_1m/USGS_one_meter_x43y450_UT_Wasatch_L4_2013.tif", "Public domain (USGS 3DEP)"),
]

# 0.5 m windows (UTM 12N NAD83, metres): name -> (E0, N0, E1, N1). 1 km x 1 km = 4 M posts = 16 MB each.
# Chosen from the 1 m class map of tile x43y450 (see roughness.py); listed here so a rerun
# fetches exactly the same windows.
UGS_WINDOWS = {
    "quarry": (432500, 4496300, 434300, 4498100),
}
N_VALID = 4      # windows per class with < 1% nodata
SEL = Path(__file__).resolve().parent / "roughness/windows.json"


def class_windows():
    """Yield (class, name, bounds) in the spread-out order chosen by select_windows.py."""
    if not SEL.exists():
        return
    for c, v in json.loads(SEL.read_text()).items():
        for w in v["ordered"]:
            e, n = w["e_km"] * 1000, w["n_km"] * 1000
            yield c, f"{c}_{w['e_km']}_{w['n_km']}", (e, n, e + 1000, n + 1000)


def nodata_frac(name):
    with rasterio.open(RAW / f"ugrc_wasatch_2013_0p5m/{name}.tif") as s:
        return float(np.isnan(s.read(1)).mean())


def fetch_ugs_window(name, bounds):
    dest = RAW / f"ugrc_wasatch_2013_0p5m/{name}.tif"
    if dest.exists():
        print("skip (exists)", dest)
        return
    dest.parent.mkdir(parents=True, exist_ok=True)
    z, tr = read_utm_window("/vsicurl/" + UGS_VRT, *bounds, nodata_to_nan=True)
    part = dest.with_name(dest.name + ".part")
    with rasterio.open(part, "w", driver="GTiff", width=z.shape[1], height=z.shape[0], count=1, dtype="float32",
                       crs="EPSG:26912", transform=tr, nodata=np.nan, compress="zstd", predictor=3, tiled=True) as d:
        d.write(z.astype(np.float32), 1)
    part.rename(dest)
    print(name, z.shape, f"{np.isnan(z).mean():.3f} nodata")
    manifest_add(MANIFEST, dest, UGS_VRT + f" window {bounds}",
                 "UGS/UGRC 2013-2014 Wasatch Front lidar via OpenTopography; Utah state data, license UNVERIFIED (treat as research until checked)")


def main():
    for url, dest, lic in FILES:
        download(url, dest)
        manifest_add(MANIFEST, dest, url, lic)
    for n, b in UGS_WINDOWS.items():
        fetch_ugs_window(n, b)
    # one in-tile cross-check window (0.5 m 2013 vs 1 m 2013 vs 1 m 2020 over the same ground)
    xw = json.loads(SEL.read_text())["steep_mountain"]["in_x43y450"][3]
    e, n = xw["e_km"] * 1000, xw["n_km"] * 1000
    fetch_ugs_window(f"steep_mountain_{xw['e_km']}_{xw['n_km']}", (e, n, e + 1000, n + 1000))
    valid = {}
    for c, name, b in class_windows():
        if valid.get(c, 0) >= N_VALID:
            continue
        fetch_ugs_window(name, b)
        if nodata_frac(name) < 0.01:
            valid[c] = valid.get(c, 0) + 1
    print("valid windows per class", valid)


if __name__ == "__main__":
    main()
