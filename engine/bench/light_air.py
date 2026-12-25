#!/usr/bin/env python3
"""light removed between two dumps of one view (A off, B on), exposure divided out, by distance and shade. usage: light_air.py RAW_A RAW_B"""
import sys, json, re, numpy as np
def load(d):
    s = d + "/shot-00000."; v = json.load(open(s + "view.json")); w, h = v["w"], v["h"]
    H = np.fromfile(s + "hdr.f16x4", "<f2").reshape(h, w, 4)[..., :3].astype(float)
    log = open(d + "/log.txt").read(); pre = float(re.findall(r"pre_exposure ([\d.e+-]+)", log)[-1])
    print(re.findall(r"stw: light e_sun.*", log)[-1][:200])
    z = np.fromfile(s + "depth.f32", "<f4").reshape(h, w); sv = np.fromfile(s + "sunvis.f32", "<f4").reshape(h, w)
    vp = np.array(v["view_proj_rte_cols"]).reshape(4, 4).T; inv = np.linalg.inv(vp)
    y, x = np.mgrid[0:h, 0:w]; ndc = np.stack([(x + .5) / w * 2 - 1, 1 - (y + .5) / h * 2, np.maximum(z, 1e-12), np.ones_like(z)], -1)
    p = ndc @ inv.T; D = np.linalg.norm(p[..., :3] / p[..., 3:], axis=-1); D[z <= 0] = np.inf
    return H / pre, D, sv
A, D, sv = load(sys.argv[1]); B, _, _ = load(sys.argv[2])
f = lambda a: np.array2string(np.round(a, 3), floatmode="fixed")
for lo, hi in ((0, 1500), (1500, 4000), (4000, 8000), (8000, 15000), (15000, 40000), (40000, 1e9)):
    for name, m in (("shade", sv < .1), ("sun", sv > .9)):
        k = m & (D >= lo) & (D < hi)
        if k.sum() < 3000: continue
        a, b = np.median(A[k], 0), np.median(B[k], 0); r = np.median(A[k] - B[k], 0)
        print("%6d-%-7.0f %-5s n %7d  off %s on %s  removed %s (b/g %.2f)  b/g %.2f -> %.2f  neg %.4f" % (lo, hi, name, k.sum(), f(a), f(b), f(r), r[2] / max(r[1], 1e-9), a[2] / a[1], b[2] / b[1], (B[k].min(-1) <= 0).mean()))
