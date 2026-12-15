"""Restore snow and rock detail in cloudy WorldCover gaps from fixed Sentinel-2 scenes."""
import os
import tempfile

import numpy as np
import rasterio
from rasterio.transform import from_bounds
from rasterio.vrt import WarpedVRT

# Launch regions fully inside low-cloud scenes in the Element 84 catalogue.
# Pin acquisition IDs so revisits do not silently change the surface.
SCENES = [
    (27.2, 27.949, 86.12, 86.99, "S2A_45RVL_20241107_0_L2A"),
    (27.949, 28.82, 86.12, 86.99, "S2A_45RVM_20241107_0_L2A"),
    (46.08, 46.84, 7.86, 8.92, "S2A_32TMS_20241116_0_L2A"),
]


def snow_bands(folder, close, span):
    lat, lon = close
    scene = next((s for y0, y1, x0, x1, s in SCENES if y0 <= lat < y1 and x0 <= lon < x1), None)
    if scene is None:
        return None
    tile = scene.split("_")[1]
    url = ("https://sentinel-cogs.s3.us-west-2.amazonaws.com/sentinel-s2-l2a-cogs/"
           f"{tile[:2]}/{tile[2]}/{tile[3:]}/2024/11/{scene}")
    dy, dx = span
    transform = from_bounds(lon-dx, lat-dy, lon+dx, lat+dy, round(dx*24000), round(dy*24000))
    def read(band):
        file = folder / f"{scene}-{band}.npy"
        if file.exists():
            return np.load(file)
        with rasterio.open(f"{url}/{band}.tif") as src, WarpedVRT(
                src, crs="EPSG:4326", transform=transform, width=round(dx*24000), height=round(dy*24000),
                resampling=rasterio.enums.Resampling.bilinear, nodata=0) as vrt:
            pixels = vrt.read(1)
        with tempfile.NamedTemporaryFile(dir=folder, delete=False) as f:
            np.save(f, pixels)
        os.replace(f.name, file)
        return pixels
    with rasterio.Env(GDAL_DISABLE_READDIR_ON_OPEN="EMPTY_DIR", GDAL_HTTP_CONNECTTIMEOUT="5",
                      GDAL_HTTP_TIMEOUT="24", CPL_VSIL_CURL_ALLOWED_EXTENSIONS=".tif"):
        return read("B03"), read("B11")


def restore_snow(color, green, swir):
    """Use green and shortwave infrared to separate snow from exposed rock."""
    missing = ~color.any(0) & (green > 0) & (swir > 0)
    g = green[missing].astype(np.float32)
    s = swir[missing].astype(np.float32)
    ndsi = (g-s)/(g+s)
    snow = np.clip((ndsi-.28)/.49, 0, 1)
    # Recover shaded snow while retaining crevasses and darker rock.
    value = np.clip(0.52*g + 420 + 1950*snow, 470, 7600)
    color[:3, missing] = value
