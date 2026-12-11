"""Registration check of the AOI elevation grid: highest 30 m cell within 3 km of a summit, and
the raw 3DEP 1/3 arc-second value at the summit coordinate.

    /data/stw/tools/venv-eco/bin/python -I layers/ecology/tools/check_dem.py <lon> <lat>
"""
import sys
from pathlib import Path

import numpy as np
import rasterio
from pyproj import Transformer

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common import DERIVED, ECO_RAW  # noqa: E402

lon, lat = float(sys.argv[1]), float(sys.argv[2])
with rasterio.open(ECO_RAW / "3dep13" / "USGS_13_n41w112.tif") as s:
    print("raw 3DEP at point:", next(s.sample([(lon, lat)]))[0])
with rasterio.open(DERIVED / "aoi" / "elev.tif") as s:
    e = s.read(1)
    x, y = Transformer.from_crs("EPSG:4326", s.crs, always_xy=True).transform(lon, lat)
    r, c = s.index(x, y)
    print("grid at point:", e[r, c])
    n = 100
    sub = e[r - n:r + n, c - n:c + n]
    i = np.unravel_index(np.argmax(sub), sub.shape)
    xx, yy = s.xy(r - n + i[0], c - n + i[1])
    print("max within 3 km:", sub.max(), Transformer.from_crs(s.crs, "EPSG:4326", always_xy=True).transform(xx, yy))
