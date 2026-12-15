"""Use public orthophotos for the detail band on top of Sentinel reflectance."""
import io
import math
import os
import tempfile

import numpy as np
import requests
from PIL import Image
from scipy import ndimage

SIZE = 3072
RADIUS = 6378137.


def xy(lat, lon):
    return RADIUS*np.radians(lon), RADIUS*np.arcsinh(np.tan(np.radians(lat)))


def ortho(cache, lat, lon):
    # A forward inset under the default 156 degree heading.
    lat -= .03
    lon += .0125 / math.cos(math.radians(lat))
    x, y = xy(lat, lon)
    half = 3000/math.cos(math.radians(lat))
    bbox = ",".join(str(round(k, 2)) for k in (x-half, y-half, x+half, y+half))
    if 45.8 < lat < 47.8 and 5.9 < lon < 10.5:
        source = "© swisstopo"
        url = "https://wms.geo.admin.ch/"
        params = dict(SERVICE="WMS", REQUEST="GetMap", LAYERS="ch.swisstopo.swissimage",
                      VERSION="1.3.0", FORMAT="image/jpeg", STYLES="", CRS="EPSG:3857",
                      BBOX=bbox, WIDTH=SIZE, HEIGHT=SIZE)
    elif 24.4 < lat < 49 and -125 < lon < -66.9:
        source = "USGS NAIP"
        url = "https://imagery.nationalmap.gov/arcgis/rest/services/USGSNAIPImagery/ImageServer/exportImage"
        params = dict(bbox=bbox, bboxSR=3857, imageSR=3857, size=f"{SIZE},{SIZE}",
                      format="jpg", compressionQuality=94, f="image")
    else:
        return None
    cache.mkdir(parents=True, exist_ok=True)
    file = cache/f"{bbox}.jpg"
    if not file.exists():
        r = requests.get(url, params=params, timeout=32)
        r.raise_for_status()
        with Image.open(io.BytesIO(r.content)) as im:
            if im.size != (SIZE, SIZE):
                return None
            im.verify()
        with tempfile.NamedTemporaryFile(dir=cache, delete=False) as f:
            f.write(r.content)
        os.replace(f.name, file)
    with Image.open(file) as im:
        srgb = np.asarray(im.convert("RGB"))
    # The orthophotos have a baked tone curve. Transfer local contrast, keeping
    # Sentinel's larger-scale colour so the new inset has no exposure boundary.
    lum = np.mean(srgb, axis=2, dtype=np.float32)/255
    if lum.std() < 0.01:
        return None
    # Separate field and ridge contrast from fine structure. Keep the broader
    # band when the renderer morphs to the 10 m level.
    local = ndimage.uniform_filter(lum, size=9)
    mean = ndimage.uniform_filter(lum, size=55)
    ratio = np.clip(((lum+.09)/(local+.09))**2 * ((local+.09)/(mean+.09))**1.15, .18, 2.8)
    ratio[(lum < .01) | (lum > .995)] = 1
    scales = {22: ratio}
    for level in (21, 20):
        n = len(scales[level+1])//2
        scales[level] = scales[level+1].reshape(n, 2, n, 2).mean(axis=(1, 3))

    def detail(a, b, level):
        xx, yy = xy(a, b)
        u, v = (xx-x)/half, (y-yy)/half
        grid = scales[level]
        n = len(grid)/2
        r = ndimage.map_coordinates(grid, [(v+1)*n-.5, (u+1)*n-.5], order=1, mode="nearest")
        weight = np.clip((1-np.maximum(abs(u), abs(v)))*5, 0, 1)
        return 1 + (r-1)*weight

    return source, (lat, lon, .0272, math.degrees(half/RADIUS)), detail
