#!/usr/bin/env python3
"""What the rock passes work on, per view: counts from STW_DUMP_LIGHT=1 dumps of runs with STW_ROCK_CHEAP=0.
The dump needs two more surfaces in the STW_DUMP_LIGHT list of apps/stw/src/main.rs: ("geology.rock_albedo", "ralbedo.f16x4", 8),
("trees_conifer.stand", "stand.f16x4", 8). Usage: python3 rock_pixels.py DIR/a/<view> ... (shot-00000.*). Lithologies 2, 3 and 5 have a rock colour."""
import json, sys
from pathlib import Path
import numpy as np

for d in map(Path, sys.argv[1:]):
    s = d / "shot-00000"
    j = json.loads(s.with_suffix(".view.json").read_text())
    w, h = j["w"], j["h"]
    rd = lambda e, t, c: np.fromfile(s.with_suffix(e), t).reshape(h, w, c)
    z = rd(".depth.f32", "<f4", 1)[..., 0]
    rk, st, nr = rd(".rock.u8x4", "u1", 4), rd(".stand.f16x4", "<f2", 4)[..., 3], rd(".tnormal.rgb10a2", "<u4", 1)[..., 0]
    sun = rd(".sunvis.f32", "<f4", 1)[..., 0]
    vp = np.array(j["view_proj_rte_cols"]).reshape(4, 4).T
    x, y = np.meshgrid((np.arange(w) + 0.5) / w * 2 - 1, 1 - (np.arange(h) + 0.5) / h * 2)
    p = np.stack([x, y, np.maximum(z, 1e-30), np.ones_like(x)], -1) @ np.linalg.inv(vp).T
    p = p[..., :3] / p[..., 3:]
    r = np.linalg.norm(p, axis=-1)
    n = np.stack([(nr >> k) & 1023 for k in (0, 10, 20)], -1) / 511.5 - 1
    n /= np.maximum(np.linalg.norm(n, axis=-1, keepdims=True), 1e-6)
    a, b = p[h // 2, w // 2], p[h // 2 + 1, w // 2]
    pix = np.arccos(np.clip(a @ b / np.linalg.norm(a) / np.linalg.norm(b), -1, 1))
    fp = r * pix / np.maximum(np.abs((n * p).sum(-1)) / r, 0.25)
    land, lith = z > 0, rk[..., 2] & 15
    ran = land & (rk[..., 0] > 0) & (rk[..., 1] > 0) & (rk[..., 3] > 0)
    pc = lambda m, of: 100 * (m & of).sum() / max(of.sum(), 1)
    no = ~np.isin(lith, (2, 3, 5))
    full = land & (rk[..., 0] == 255) & ~no & ((rk[..., 2] < 128) | (st >= -1))
    print(f"{d.name}: land {100 * land.mean():.1f} % of the frame, material run on {pc(ran, land):.1f} % of land")
    print(f"  of those: no rock colour {pc(no, ran):.1f} %, mapped tree {pc(st < -3.5, ran):.1f} %, crowns over 98 % {pc((st <= -1.98) & (st >= -3.5), ran):.1f} %, any of them {pc(no | (st <= -1.98), ran):.1f} %, cover under 2 % {pc(rk[..., 0] < 5, ran):.1f} %, no sun {pc(sun <= 0, ran):.1f} %")
    print(f"  detail: rock fills {pc(full, land):.1f} % of land, mapped trees {pc(st < -3.5, land):.1f} %")
    f = fp[ran]
    if f.size:
        lv = {S: 100 * (S / f > 2).mean() for S in (32, 16, 4, 1, 0.25, 0.0625)}
        print(f"  footprint m, 10/50/90 %: {np.percentile(f, [10, 50, 90]).round(3)}; levels drawn, % of rock pixels: " + ", ".join(f"{k} m {v:.0f}" for k, v in lv.items()) + f"; mean {sum(lv.values()) / 100:.2f}")
