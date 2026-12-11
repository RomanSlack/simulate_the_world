"""Pick the two Two Trees sites from Copernicus GLO-30 (world-state-0005).

Run: /data/stw/.venv/bin/python -I layers/world-state/tools/two_trees_sites.py > bench/worlds/two-trees/sites.json

For each site, search a disc around a seed point for the GLO-30 cell nearest
the seed whose elevation is inside the Wasatch subalpine fir band (S5 README:
about 9,000 to 10,500 ft, 2,743 to 3,200 m) and whose slope is moderate, then
report elevation (EGM2008 orthometric, as GLO-30 stores it), slope and aspect
(clockwise from north) from a 3x3 Horn gradient. These are the captured
`ground` inputs of the hermetic grow events; ecology placement does not exist
yet, so the choice of point is ours, not the vegetation map's.
"""

import json
import math
import sys
from pathlib import Path

import numpy as np
import rasterio

TILE = Path("/data/stw/raw/copernicus_glo30/Copernicus_DSM_COG_10_N40_00_W112_00_DEM.tif")

SITES = [
    # name, seed lat, seed lon, search radius m, elevation band m, max slope deg
    ("twin-peaks-fir", 40.5958, -111.7311, 2500.0, (2950.0, 3050.0), 25.0),  # S0's Twin Peaks summit, 3,453 m
    ("brighton-fir", 40.5850, -111.5880, 2000.0, (2850.0, 2950.0), 20.0),  # above Lake Mary, Big Cottonwood Canyon
]


def main():
    with rasterio.open(TILE) as ds:
        z = ds.read(1).astype(np.float64)
        tr = ds.transform
    dlon, dlat = tr.a, -tr.e  # degrees per pixel
    out = []
    for name, lat0, lon0, radius, (zlo, zhi), smax in SITES:
        mlat = 111_132.0  # m per degree latitude at 40.6 N (approximate, for search only)
        mlon = 111_320.0 * math.cos(math.radians(lat0))
        col0 = int((lon0 - tr.c) / dlon)
        row0 = int((tr.f - lat0) / dlat)
        rpx = int(radius / (dlat * mlat)) + 2
        best = None
        for r in range(row0 - rpx, row0 + rpx + 1):
            for c in range(col0 - rpx, col0 + rpx + 1):
                lat = tr.f - (r + 0.5) * dlat
                lon = tr.c + (c + 0.5) * dlon
                d = math.hypot((lat - lat0) * mlat, (lon - lon0) * mlon)
                if d > radius or not (zlo <= z[r, c] <= zhi):
                    continue
                w = z[r - 1 : r + 2, c - 1 : c + 2]
                dx = dlon * mlon
                dy = dlat * mlat
                # Horn 1981: east and north gradients (rows run south).
                gx = ((w[0, 2] + 2 * w[1, 2] + w[2, 2]) - (w[0, 0] + 2 * w[1, 0] + w[2, 0])) / (8 * dx)
                gy = ((w[0, 0] + 2 * w[0, 1] + w[0, 2]) - (w[2, 0] + 2 * w[2, 1] + w[2, 2])) / (8 * dy)
                slope = math.degrees(math.atan(math.hypot(gx, gy)))
                if slope > smax:
                    continue
                # Aspect: direction the slope faces (downhill), clockwise from north.
                aspect = (math.degrees(math.atan2(-gx, -gy)) + 360.0) % 360.0
                if best is None or d < best[0]:
                    best = (d, lat, lon, float(z[r, c]), slope, aspect)
        if best is None:
            sys.exit(f"no cell found for {name}")
        d, lat, lon, elev, slope, aspect = best
        out.append(
            {
                "name": name,
                "lat_deg": round(lat, 7),
                "lon_deg": round(lon, 7),
                "elev_m_egm2008": round(elev, 2),
                "slope_deg": round(slope, 2),
                "aspect_deg": round(aspect, 2),
                "dist_from_seed_m": round(d, 1),
                "source": "Copernicus GLO-30 N40 W112, 3x3 Horn gradient, cell centre",
            }
        )
    json.dump(out, sys.stdout, indent=1)
    sys.stdout.write("\n")


if __name__ == "__main__":
    main()
