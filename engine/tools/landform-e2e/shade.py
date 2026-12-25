"""Hillshades: lidar | 30 m alone | today's noise | landforms, same light and scale (north up is not kept: cell axes).
    python shade.py DATA_DIR A|B OUT.jpg [w w w]     default: the first window drawn in each zone"""
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

d, s = Path(sys.argv[1]), sys.argv[2]
meta = json.load(open(d / "windows.json"))
p, n = meta["pad18"] * 32, (meta["w18"] + 2 * meta["pad18"]) * 32
w = [int(x) for x in sys.argv[4:]] or [0, 1, 2]
t = np.fromfile(d / "truth.f32", "<f4").reshape(-1, n, n)
b = np.fromfile(d / f"out{s}.f32", "<f4").reshape(-1, 4, n, n)
z = n - 2 * p
im = Image.new("L", (4 * z + 24, len(w) * (z + 24)), 255)
dr = ImageDraw.Draw(im)
for r, k in enumerate(w):
    m = np.array(meta["windows"][k]["metric"]) / 32
    q = np.linalg.inv(m)
    for c, (name, h) in enumerate([("hidden lidar", t[k]), ("30 m heights alone", b[k, 0]), ("noise, engine today", b[k, 1]), ("landforms", b[k, 2])]):
        g = np.gradient(h.astype(float))
        e, o = q[0, 0] * g[1] + q[0, 1] * g[0], q[1, 0] * g[1] + q[1, 1] * g[0]
        l = np.array([-.5, .5, .7071])  # from the north-west, 45 degrees up
        v = np.clip((-e * l[0] - o * l[1] + l[2]) / np.sqrt(1 + e * e + o * o), 0, 1)
        im.paste(Image.fromarray((40 + 215 * v[p:-p, p:-p]).astype("u1")), (c * (z + 8), r * (z + 24) + 24))
        dr.text((c * (z + 8) + 4, r * (z + 24) + 6), f"{name}   window {k} {meta['windows'][k]['zone']} E{meta['windows'][k]['e']} N{meta['windows'][k]['n']}, start {s}", fill=0)
im.save(sys.argv[3], quality=78)
