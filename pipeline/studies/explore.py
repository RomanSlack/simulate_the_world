"""Exploration helper: hillshade of a UTM window from any raster, saved to $STW_DATA/studies/explore.
Usage: python explore.py <raster path or URL> E0 N0 E1 N1 out_name [step]"""
import sys

import numpy as np
from PIL import Image

from common import WORK, hillshade, read_utm_window

src, e0, n0, e1, n1, name = sys.argv[1], *map(float, sys.argv[2:6]), sys.argv[6]
step = int(sys.argv[7]) if len(sys.argv) > 7 else 1
if src.startswith("http"):
    src = "/vsicurl/" + src
z, tr = read_utm_window(src, e0, n0, e1, n1)
z = z[::step, ::step]
res = abs(tr.a) * step
if res < 0.01:  # geographic degrees: convert to metres at the window's latitude
    lat = np.radians((n0 + n1) / 2)
    hs = hillshade(z, res * 111320 * np.cos(lat), abs(tr.e) * step * 110950)
else:
    hs = hillshade(z, res)
out = WORK / "explore"
out.mkdir(parents=True, exist_ok=True)
img = Image.fromarray((hs * 255).astype(np.uint8))
if max(img.size) > 900:
    img.thumbnail((900, 900))
img.save(out / f"{name}.png")
print(name, z.shape, "res", res, "z", np.nanmin(z), np.nanmax(z), "nan", np.isnan(z).mean())
