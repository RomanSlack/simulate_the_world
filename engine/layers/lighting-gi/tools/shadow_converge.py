#!/usr/bin/env python3
"""Frames until the range's cast shadow settles (lighting-gi-0016).

    python3 -I shadow_converge.py SHOT_DIR [TOL]

Reads `shot-00000.sunvis.wNNNN.f16` (STW_DUMP_EVERY) and the shot's depth and camera; on
range pixels (rows 280 to 620 of 1080, geometry farther than 2 km) prints the shadow amount
mean(1 - V) per dumped frame and the first frame after which it stays within TOL (default
5%) of the final value.
"""
import glob
import json
import re
import sys

import numpy as np

d = sys.argv[1]
tol = float(sys.argv[2]) if len(sys.argv) > 2 else 0.05
v = json.load(open(f'{d}/shot-00000.view.json'))
W, H = v['w'], v['h']
depth = np.fromfile(f'{d}/shot-00000.depth.f32', np.float32).reshape(H, W)
inv = np.linalg.inv(np.array(v['view_proj_rte_cols']).reshape(4, 4).T)
ys, xs = np.mgrid[0:H, 0:W]
ndc = np.stack([(xs + 0.5) / W * 2 - 1, 1 - (ys + 0.5) / H * 2, np.maximum(depth, 1e-30), np.ones_like(depth)], -1)
p = ndc @ inv.T
dist = np.linalg.norm(p[..., :3] / p[..., 3:], axis=-1)
m = (depth > 0) & (dist > 2000)
m[:280] = False
m[620:] = False
rows = []
for f in sorted(glob.glob(f'{d}/shot-00000.sunvis.w*.f16')):
    n = int(re.search(r'\.w(\d+)\.f16', f).group(1))
    s = np.fromfile(f, np.float16).astype(np.float32).reshape(H, W)
    rows.append((n, float((1 - np.clip(s[m], 0, 1)).mean())))
final = rows[-1][1]
conv = next(n for i, (n, a) in enumerate(rows) if all(abs(b - final) <= tol * final for _, b in rows[i:]))
print(json.dumps({'frames': [r[0] for r in rows], 'shadow': [round(r[1], 5) for r in rows], 'final': round(final, 5), 'converged_frame': conv}))
