"""Lidar canopy on the tree map's own cells (ADR 0166): where real tree groups stand and how tall.

  python layers/trees-conifer/tools/tree_field.py      (from engine/)

In: $STW_DATA/derived/geology/lidar_canopy/v2/chm1m/*.npz (1 m canopy heights, USGS 3DEP Wasatch
2013, UTM 12N). Out: $STW_DATA/derived/ecology/tree_field/v1/front.bin: "STWTRF01", u32 face, i0,
j0, ni, nj, then two bytes per level-21 cell (i fastest): 0 not measured, else 1 + 254 x share of
the cell's canopy above 3 m; canopy top in 0.25 m.
"""
import glob, os, struct, sys
import numpy as np
from pyproj import Transformer
sys.path.insert(0, ".")
from pipeline.geo import latlon_to_cell

DATA = os.environ.get("STW_DATA", "/data/stw")
LEVEL = 21
ll = Transformer.from_crs(26912, 4326, always_xy=True)
parts = []
for p in sorted(glob.glob(f"{DATA}/derived/geology/lidar_canopy/v2/chm1m/*.npz")):
    z = np.load(p)
    can = z["can"]
    h, w = can.shape
    x, y = np.meshgrid(int(z["ux0"]) + np.arange(w) + 0.5, int(z["uy1"]) - np.arange(h) - 0.5)
    lon, lat = ll.transform(x.ravel(), y.ravel())
    face, i, j = latlon_to_cell(lat, lon, LEVEL)[:3]
    ok = np.isfinite(can.ravel())
    assert len(np.unique(face)) == 1
    parts.append((int(np.ravel(face)[0]), np.asarray(i)[ok].astype(np.int64), np.asarray(j)[ok].astype(np.int64), can.ravel()[ok]))
assert len({q[0] for q in parts}) == 1
i, j, c = (np.concatenate([q[k] for q in parts]) for k in (1, 2, 3))
i0, j0 = i.min(), j.min()
ni, nj = int(i.max() - i0 + 1), int(j.max() - j0 + 1)
k = (j - j0) * ni + i - i0
n = np.bincount(k, minlength=ni * nj)
over = np.bincount(k, weights=c >= 3.0, minlength=ni * nj)
top = np.zeros(ni * nj)
np.maximum.at(top, k, c)
ok = n >= 8
out = np.zeros((ni * nj, 2), np.uint8)
out[ok, 0] = 1 + np.round(254 * over[ok] / n[ok])
out[ok, 1] = np.clip(np.round(top[ok] * 4), 0, 255)
d = f"{DATA}/derived/ecology/tree_field/v1"
os.makedirs(d, exist_ok=True)
with open(f"{d}/front.bin", "wb") as f:
    f.write(b"STWTRF01" + struct.pack("<5I", parts[0][0], i0, j0, ni, nj) + out.tobytes())
print(f"{ni} x {nj} cells, measured {ok.mean():.2f}, cover {(over[ok] / n[ok]).mean():.3f}, face {parts[0][0]}")
