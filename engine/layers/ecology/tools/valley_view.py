"""Count 30 m community cells in the Valley View ground sector, before occlusion.

Run with /data/stw/tools/venv-eco/bin/python -I layers/ecology/tools/valley_view.py
"""
import csv
import math
import os
from pathlib import Path

import numpy as np
import rasterio
from pyproj import Geod, Transformer
from rasterio.windows import Window

root = Path(os.environ.get("STW_DATA", "/data/stw")) / "derived/ecology"
with (Path(__file__).resolve().parents[1] / "data/community_ids.csv").open() as f:
    names = {int(row["id"]): row["name"] for row in csv.DictReader(f)}
names.update({1022: "Water", 1023: "No data"})

# The owner's 16:9 stand. Compute true bearings rather than assuming grid north.
lon, lat, heading = -111.858794, 40.701214, 156
half_angle = math.degrees(math.atan(math.tan(math.radians(20)) * 16 / 9))
with rasterio.open(root / "aoi/bps.tif") as src:
    project = Transformer.from_crs(4326, src.crs, always_xy=True)
    row, col = src.index(*project.transform(lon, lat))
    # Pad the 10 km radius for projection scale and subcell camera offset.
    window = Window(col - 360, row - 360, 721, 721)
    y, x = np.indices((window.height, window.width))
    east, north = src.window_transform(window) * (x + 0.5, y + 0.5)
    lons, lats = project.transform(east, north, direction="INVERSE")
    geod = Geod(ellps="WGS84")
    bearing, _, distance = geod.inv(
        np.full_like(lons, lon), np.full_like(lats, lat), lons, lats
    )
    sector = np.abs((bearing - heading + 180) % 360 - 180) <= half_angle
    for path in ("envelope/cls30_bps.npy", "field/v2/bps30.npy", "field/v2/dominant30.npy"):
        grid = np.load(root / path, mmap_mode="r")
        assert grid.shape == src.shape
        print(path, "at eye:", names[grid[row, col]])
        cells = grid[window.toslices()]
        for near, far in [(0, 300), (300, 1000), (1000, 3000), (3000, 10000)]:
            band = cells[sector & (distance >= near) & (distance < far)]
            ids, counts = np.unique(band, return_counts=True)
            print(f"{near:4d} to {far:5d} m, n={len(band)}")
            for i in np.argsort(-counts):
                print(f"  {counts[i]:5d} {100 * counts[i] / len(band):6.2f}%  {ids[i]:4d}  {names[ids[i]]}")

    # Crossings along the centerline, sampled every 5 m on the same 30 m grid.
    m = np.arange(0, 3000, 5)
    lng, latitudes, _ = geod.fwd(
        np.full(m.shape, lon), np.full(m.shape, lat), np.full_like(m, heading), m
    )
    rows, cols = rasterio.transform.rowcol(src.transform, *project.transform(lng, latitudes))
    classes = np.load(root / "field/v2/dominant30.npy", mmap_mode="r")[rows, cols]
    print("Centerline changes in the v2 dominant map")
    for k in np.flatnonzero(np.diff(classes, prepend=-1)):
        print(f"{m[k]:4d} m  {names[classes[k]]}")
