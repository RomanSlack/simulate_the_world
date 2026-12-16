"""Great Salt Lake water-surface ellipsoidal height grid (water-lakes-0003).

The natural level (Decision 1: 4,207.0 ft NGVD29 annual mean) goes through the same
datum chain as terrain v4's lidar heights (terrain/v4 index.json "datum"):
  H_NGVD29 (US survey ft -> m)
  + VERTCON (NGVD29 -> NAVD88, NOAA grid us_noaa_vertconw.tif, PROJ CDN)
  + N_GEOID18 (NAVD88 -> NAD83(2011) ellipsoidal, us_noaa_g2018u0.tif)
  -> ITRF2014 at epoch 2020.0 (time-dependent Helmert, PROJ, EPSG:6319 -> EPSG:7912)
The Copernicus heights under the lake were lowered by terrain's measured 1.2 m bias
against this same lidar chain, so bed and water share one reference.
Output: JSON grid (lat rows north to south, lon columns west to east), metres.

Usage: /data/stw/.venv/bin/python -I level_grid.py OUT.json
"""
import json
import sys

import numpy as np
import pyproj
import rasterio

DATA = "/data/stw"
FT = 1200.0 / 3937.0  # US survey foot (NGVD29 gauge datum)
LEVEL_FT = 4207.0
BOX = (39.95, 42.05, -113.85, -111.55)  # S, N, W, E: the region raster's box
STEP = 0.05


def sample(path, lats, lons):
    with rasterio.open(path) as r:
        return np.array([v[0] for v in r.sample(list(zip(lons, lats)))], dtype=np.float64)


def main(out):
    s, n, w, e = BOX
    lats = np.arange(n, s - 1e-9, -STEP)
    lons = np.arange(w, e + 1e-9, STEP)
    la, lo = np.meshgrid(lats, lons, indexing="ij")
    la, lo = la.ravel(), lo.ravel()
    vc = sample(f"{DATA}/raw/lakes/vertcon/us_noaa_vertconw.tif", la, lo)
    n18 = sample(f"{DATA}/proj/us_noaa_g2018u0.tif", la, lo + 360.0)  # grid in 0..360 E
    h83 = LEVEL_FT * FT + vc + n18
    t = pyproj.Transformer.from_crs("EPSG:6319", "EPSG:7912", always_xy=True)
    _, _, hitrf, _ = t.transform(lo, la, h83, np.full_like(h83, 2020.0))
    grid = np.asarray(hitrf).reshape(len(lats), len(lons))
    rep = {
        "schema": "stw.water-lakes.level-grid/1",
        "body": "Great Salt Lake",
        "level_ngvd29_ft": LEVEL_FT,
        "chain": "NGVD29 ft (US survey) + VERTCON + GEOID18 -> NAD83(2011) h -> ITRF2014 @2020.0 (PROJ)",
        "north": float(lats[0]), "west": float(lons[0]), "step_deg": STEP,
        "rows": len(lats), "cols": len(lons),
        "vertcon_m": [float(vc.min()), float(vc.max())],
        "geoid18_m": [float(n18.min()), float(n18.max())],
        "itrf_minus_nad83_m": [float((np.asarray(hitrf) - h83).min()), float((np.asarray(hitrf) - h83).max())],
        "h_ellipsoidal_m": grid.round(4).tolist(),
    }
    json.dump(rep, open(out, "w"))
    print({k: v for k, v in rep.items() if k != "h_ellipsoidal_m"}, "h range", grid.min(), grid.max())


if __name__ == "__main__":
    main(sys.argv[1])
