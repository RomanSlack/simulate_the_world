"""Print CRS, bounds, resolution of a remote raster (VRT/COG) opened through /vsicurl/."""
import sys

import rasterio

with rasterio.Env(GDAL_DISABLE_READDIR_ON_OPEN="EMPTY_DIR"):
    with rasterio.open("/vsicurl/" + sys.argv[1]) as s:
        print(s.crs, s.bounds, s.res, s.shape, s.nodata, s.dtypes)
