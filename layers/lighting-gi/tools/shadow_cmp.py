#!/usr/bin/env python3
"""Engine light.sun_vis vs the CPU ray-cast reference (examples/shadow-ref.rs), lighting-gi-0014.

    python3 -I shadow_cmp.py STEM [STRIDE] [ENGINE_SUNVIS]

STEM: a shot with STW_DUMP_LIGHT dumps and STEM.ref.f32. Prints JSON: cast-shadow fractions
(V < 0.5, on faces turned to the sun in the reference, n.l > 0.05), misses and false
shadows, boundary distance (engine boundary pixel to nearest reference boundary and back,
px) and edge width (pixels with 0.1 < V < 0.9 per boundary pixel, px), overall and by
distance band.
"""
import json
import sys

import numpy as np
from scipy import ndimage

stem = sys.argv[1]
s = int(sys.argv[2]) if len(sys.argv) > 2 else 2
eng_path = sys.argv[3] if len(sys.argv) > 3 else stem + '.sunvis.f32'
view = json.load(open(stem + '.view.json'))
W, H = view['w'], view['h']
ref = np.fromfile(stem + '.ref.f32', np.float32).reshape(6, H, W)
eng = np.fromfile(eng_path, np.float32).reshape(H, W)
# the stride grid
rows = np.where(~np.all(np.isnan(ref[5]), axis=1))[0]
cols = np.where(~np.all(np.isnan(ref[5]), axis=0))[0]
y0, x0 = rows.min(), cols.min()
R = ref[:, y0::s, x0::s]
E = eng[y0::s, x0::s]
vr, nl, dist = R[0], R[1], R[5]
ok = ~np.isnan(vr)


def boundary(v):
    b = v < 0.5
    edge = b ^ ndimage.binary_erosion(b)
    return b, edge


def stats(mask):
    face = ok & mask & (nl > 0.05)
    br, er = boundary(np.where(face, vr, 1.0))
    be, ee = boundary(np.where(face, E, 1.0))
    er &= face
    ee &= face
    out = {'pixels': int(face.sum())}
    if face.sum() == 0:
        return out
    out['shadow_ref'] = float(br[face].mean())
    out['shadow_eng'] = float(be[face].mean())
    out['missed'] = float((br & ~be)[face].mean())
    out['false'] = float((be & ~br)[face].mean())
    out['iou'] = float((br & be)[face].sum() / max((br | be)[face].sum(), 1))
    if er.sum() and ee.sum():
        de = ndimage.distance_transform_edt(~ee) * s
        dr = ndimage.distance_transform_edt(~er) * s
        out['bdist_ref_to_eng_px_p50_p90'] = [float(np.percentile(de[er], 50)), float(np.percentile(de[er], 90))]
        out['bdist_eng_to_ref_px_p50_p90'] = [float(np.percentile(dr[ee], 50)), float(np.percentile(dr[ee], 90))]
        pen_r = ((vr > 0.1) & (vr < 0.9) & face).sum()
        pen_e = ((E > 0.1) & (E < 0.9) & face).sum()
        out['edge_width_px_ref'] = float(pen_r * s / er.sum())
        out['edge_width_px_eng'] = float(pen_e * s / ee.sum())
    return out


res = {'all': stats(np.ones_like(ok))}
for a, b in [(0, 8e3), (8e3, 12e3), (12e3, 18e3), (18e3, 1e9)]:
    res[f'{a / 1e3:.0f}-{min(b, 99e3) / 1e3:.0f}km'] = stats((dist >= a) & (dist < b))
print(json.dumps(res, indent=1))
