#!/usr/bin/env python3
"""Sky the engine draws against the sky light it gives the ground (lane shade-truth).

  dome.py DIR NAME    reads NAME-{n,e,s,w,u}-shot-00000.{view.json,hdr.f16x4,depth.f32}

The five stills are 90 degree square views at one stand: heading 0, 90, 180, 270 at pitch 0
and one at pitch 90 (bench/dome.sh). Each pixel is unprojected with its own camera, weighted
by its solid angle, and only pixels without geometry (reversed depth 0) count as sky.
Prints W m^-2 (linear Rec.709 r, g, b):
  dome     integral of the drawn radiance x cos over the open sky (without 1 degree around the Sun), and that divided by the
           open share of the cosine-weighted hemisphere (terrain and trees cut the rest)
  engine   e_sky the surfaces get, the clear sky and the cloudy over clear ratio
"""
import json
import sys

import numpy as np

d, name = sys.argv[1], sys.argv[2]
E = np.zeros(3)
solid = 0.0
covered = 0.0
bands = {}
grid = {}
for f in "nesuw":
    s = f"{d}/{name}-{f}-shot-00000"
    v = json.load(open(s + ".view.json"))
    w, h = v["w"], v["h"]
    hdr = np.fromfile(s + ".hdr.f16x4", np.float16).astype(np.float64).reshape(h, w, 4)[..., :3] / v["pre_exposure"]
    depth = np.fromfile(s + ".depth.f32", np.float32).reshape(h, w)
    vp = np.array(v["view_proj_rte_cols"]).reshape(4, 4).T
    x = (np.arange(w) + 0.5) / w * 2 - 1
    y = 1 - (np.arange(h) + 0.5) / h * 2
    X, Y = np.meshgrid(x, y)
    inv = np.linalg.inv(vp)
    p = np.stack([X, Y, np.full_like(X, 0.5), np.ones_like(X)], -1) @ inv.T
    r = p[..., :3] / p[..., 3:4]
    r /= np.linalg.norm(r, axis=-1, keepdims=True)
    # forward ray (reversed Z may flip the sign of the unprojected point)
    c = r[h // 2, w // 2]
    up = np.array(v["camera_ecef"])
    a, b = 6378137.0, 6356752.314245
    up = up / np.array([a * a, a * a, b * b])
    up /= np.linalg.norm(up)
    fov = 2 * np.arccos(np.clip(np.dot(r[h // 2, 0], r[h // 2, -1]), -1, 1)) / 2
    k = np.tan(fov / 2) ** 2 * 4 / (w * h)
    cosang = r @ (c / np.linalg.norm(c))
    omega = k * cosang ** 3
    cz = r @ up
    # a cube face counts its own part of the sphere only: faces share edges, no overlap at 90 deg
    m = cz > 0
    sun = np.array(v["sun_dir"])
    # the solar disc is the sun's light, not the sky's
    sky = m & (depth == 0.0) & (r @ sun < np.cos(np.radians(1.0)))
    wgt = omega * np.maximum(cz, 0)
    E += (hdr * (wgt * sky)[..., None]).sum((0, 1))
    solid += (wgt * sky).sum()
    covered += (wgt * m).sum()
    el = np.degrees(np.arcsin(np.clip(cz, -1, 1)))
    j = np.s_[1::3, 1::3]
    grid[f + "_L"], grid[f + "_d"], grid[f + "_o"] = hdr[j].astype(np.float32), r[j].astype(np.float32), (omega * sky)[j].astype(np.float32) * 9
    for lo in range(0, 90, 15):
        q = sky & (el >= lo) & (el < lo + 15)
        if q.any():
            t = bands.setdefault(lo, [np.zeros(3), 0.0])
            t[0] += (hdr * (omega * q)[..., None]).sum((0, 1))
            t[1] += (omega * q).sum()
np.savez_compressed(f"{d}/{name}.npz", up=up, sun=sun, light=np.array(v["light"]), camera=v["camera_ecef"], **grid)
es, ek, ec, ra = map(np.array, v["light"])
mu = float(sun @ up)
f3 = lambda a: " ".join(f"{q:8.2f}" for q in a)
print(f"{name}: cosine hemisphere covered {covered / np.pi:.4f} (1 expected), open to the sky {solid / np.pi:.3f}")
print("  dome, open part     ", f3(E))
print("  dome / open share   ", f3(E * np.pi / solid))
print("  engine e_sky        ", f3(ek))
print("  engine / dome       ", f3(ek / (E * np.pi / solid)))
print("  clear e_sky         ", f3(ec), "  ratio", f3(ra))
print("  sun normal          ", f3(es), f"  sun el {np.degrees(np.arcsin(mu)):.1f}")
print("  shade / sunlit level", f3(ek / (ek + es * mu)))
for lo, (l, o) in sorted(bands.items()):
    print(f"  mean radiance {lo:2d}-{lo + 15:2d} deg", f3(l / o))
