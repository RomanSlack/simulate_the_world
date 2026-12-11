"""BpS composition of a disc around a lon/lat point in the AOI (ecology-0003 probe).

    /data/stw/tools/venv-eco/bin/python -I layers/ecology/tools/probe_point.py <lon> <lat> <radius_m>
"""
import sys
from pathlib import Path

import numpy as np
import pandas as pd
import rasterio
from pyproj import Transformer

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common import DERIVED, RAW  # noqa: E402

lon, lat, rad = map(float, sys.argv[1:4])
with rasterio.open(DERIVED / "aoi" / "bps.tif") as s:
    b = s.read(1)
    e = rasterio.open(DERIVED / "aoi" / "elev.tif").read(1)
    x, y = Transformer.from_crs("EPSG:4326", s.crs, always_xy=True).transform(lon, lat)
    r, c = rasterio.transform.rowcol(s.transform, x, y)
n = int(rad / 30)
yy, xx = np.mgrid[-n:n + 1, -n:n + 1]
m = xx ** 2 + yy ** 2 <= n * n
win = b[r - n:r + n + 1, c - n:c + n + 1][m]
ew = e[r - n:r + n + 1, c - n:c + n + 1][m]
lut = pd.read_csv(RAW / "landfire" / "models" / "LF16_BPS.csv").set_index("VALUE")
u, k = np.unique(win, return_counts=True)
print(f"centre BpS {lut.loc[b[r, c]].BPS_NAME} ({b[r, c]}), elev {e[r, c]:.0f} m")
for v, cnt in sorted(zip(u, k), key=lambda t: -t[1]):
    print(f"{100 * cnt / win.size:5.1f}%  {lut.loc[v].BPS_NAME}  (elev p50 {np.median(ew[win == v]):.0f} m)")
