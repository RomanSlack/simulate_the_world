"""The same west-face hillshade from the engine's level 23 height pages (1.2 m, what terrain
draws) for comparison with hillshade_check.py on the 1 m DTM. Usage: python hillshade_pages.py OUT.jpg"""
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_rock as br  # noqa: E402

LAT0, LAT1, LON0, LON1 = 40.6560, 40.6680, -111.7860, -111.7720
g = json.loads((br.HLS / "grid.json").read_text())
face, ci0, cj0, ni, nj = g["face"], g["ci0"], g["cj0"], g["ni"], g["nj"]
jj, ii = np.meshgrid(np.arange(nj) + cj0, np.arange(ni) + ci0, indexing="ij")
lat, lon = br.cell_latlon(face, 18, ii, jj)
m = (lat > LAT0) & (lat < LAT1) & (lon > LON0) & (lon < LON1)
a0, a1 = ii[m].min() * 32, (ii[m].max() + 1) * 32
b0, b1 = jj[m].min() * 32, (jj[m].max() + 1) * 32
lev = br.HeightLevel(23)
P = br.PAGE
h = np.full((b1 - b0, a1 - a0), np.nan)
for pj in range(b0 // P, (b1 - 1) // P + 1):
    for pi in range(a0 // P, (a1 - 1) // P + 1):
        pg = lev.page((face, pi, pj))
        if pg is None:
            continue
        b = (pg.shape[0] - P) // 2
        core = pg[b:b + P, b:b + P]
        y0, x0 = pj * P - b0, pi * P - a0
        ys, xs = slice(max(y0, 0), min(y0 + P, h.shape[0])), slice(max(x0, 0), min(x0 + P, h.shape[1]))
        h[ys, xs] = core[ys.start - y0:ys.stop - y0, xs.start - x0:xs.stop - x0]
print(f"L23 mosaic {h.shape}, filled {np.isfinite(h).mean():.3f}")
h = np.where(np.isfinite(h), h, np.nanmean(h))
ci, cj = (a0 + a1) // 2, (b0 + b1) // 2
dx, dy = br.cell_metres(23, face, ci, cj)
la, lo = br.cell_latlon(face, 23, ci, cj)
la1, lo1 = br.cell_latlon(face, 23, ci + 1, cj)
la2, lo2 = br.cell_latlon(face, 23, ci, cj + 1)
ei = np.array([(lo1 - lo) * np.cos(np.radians(la)), la1 - la]); ei /= np.linalg.norm(ei)
ej = np.array([(lo2 - lo) * np.cos(np.radians(la)), la2 - la]); ej /= np.linalg.norm(ej)
gj, gi = np.gradient(h, dy, dx)
ge, gn = gi * ei[0] + gj * ej[0], gi * ei[1] + gj * ej[1]
n = np.stack([-ge, -gn, np.ones_like(ge)], -1); n /= np.linalg.norm(n, axis=-1, keepdims=True)
el, az = np.radians(30.0), np.radians(250.0)
hs = np.clip(n @ np.array([np.cos(el) * np.sin(az), np.cos(el) * np.cos(az), np.sin(el)]), 0, 1)
print(f"grid axes (east, north): i {ei.round(3)}, j {ej.round(3)}; spacing {dx:.2f} x {dy:.2f} m")
img = (255 * hs ** 0.8).astype(np.uint8)
if ej[1] < 0:  # put north up
    img = img[::-1]
Image.fromarray(img).save(sys.argv[1], quality=88)
slope = np.degrees(np.arctan(np.hypot(ge, gn)))
from scipy import ndimage
rock = ndimage.uniform_filter(slope, 13) > 40
s = slope[rock]
print(f"steep share {rock.mean():.3f}; slope p10/50/90 {np.percentile(s, [10, 50, 90]).round(1)}; >60 {(s > 60).mean():.3f}; >70 {(s > 70).mean():.3f}")

# What survives at the cell sizes terrain draws at distance: 4 px target, so about 4 m cells at
# 1 km and 12 m at 3 km on a 1080p 60 deg view (1 mrad per pixel). Vertex normals are smooth
# between vertices, so the shading only sees heights at the drawn level. Downsample by box means
# (level 21: 4x, level 19: 16x), upsample bilinearly, hillshade, and compare the ledge band (3 to 15 m).
def shade_of(hh):
    gj_, gi_ = np.gradient(hh, dy, dx)
    ge_, gn_ = gi_ * ei[0] + gj_ * ej[0], gi_ * ei[1] + gj_ * ej[1]
    nn = np.stack([-ge_, -gn_, np.ones_like(ge_)], -1); nn /= np.linalg.norm(nn, axis=-1, keepdims=True)
    return np.clip(nn @ np.array([np.cos(el) * np.sin(az), np.cos(el) * np.cos(az), np.sin(el)]), 0, 1)
H, W = (h.shape[0] // 16) * 16, (h.shape[1] // 16) * 16
h0 = h[:H, :W]
panels, ref = [], None
for k, name in ((1, "L23 1.2 m"), (2, "L22 2.4 m (~0.6 km)"), (4, "L21 4.8 m (~1.2 km)"), (8, "L20 9.6 m (~2.4 km)"), (16, "L19 19 m (~5 km)")):
    hk = h0.reshape(H // k, k, W // k, k).mean((1, 3))
    hu = ndimage.zoom(hk, k, order=1)[:H, :W]
    sh = shade_of(hu)
    band = ndimage.gaussian_filter(sh, 1.0) - ndimage.gaussian_filter(sh, 5.0)  # ledge band, about 3 to 15 m
    sd = band[rock[:H, :W]].std()
    ref = ref or sd
    print(f"{name}: hillshade 3-15 m band std on steep ground {sd:.4f} ({sd / ref:.2f} of L23)")
    if k in (1, 4, 16):
        panels.append((255 * sh ** 0.8).astype(np.uint8).T)  # north up (i runs south, j east)
c0, c1 = 400, 1000  # crop rows (north to south) through the ribbed spurs
crop = [p[c0:c1, 200:800] for p in panels]
Image.fromarray(np.concatenate([np.concatenate([c, np.full((c.shape[0], 8), 255, np.uint8)], 1) for c in crop], 1)).save(sys.argv[1].replace(".jpg", "_levels.jpg"), quality=85)
