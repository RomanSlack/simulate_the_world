"""Class 1 SMA with and without NIR on the Olympus face (forest1's question 2026-12-12).
HLS June composite reflectance (bgrn, raw) for all members so the bands are consistent.
"""
import json
import numpy as np
D = "/workspace/stw/derived/geology/rock/v2/"
z = np.load(D + "diag.npz")
h = np.load("/workspace/stw/derived/terrain/albedo/hls-june/composite.npz")
bgrn = h["train_bgrn"].astype(np.float64)
sc = 1e4 if np.nanmax(bgrn) > 10 else 1.0
bgrn = np.moveaxis(bgrn / sc, 0, -1)  # (j, i, 4) b g r n
rgbn = bgrn[..., [2, 1, 0, 3]]        # r g b n
ok = h["train_nobs"] > 0
lith, cliff, ndvi, mu, f, lat, lon = (z[k] for k in ("lith", "cliff", "ndvi", "mu", "f", "lat", "lon"))
print("bgrn max", np.nanmax(bgrn), "scale", sc)
q = (lith == 2) & ok
bare = q & (ndvi < 0.25) & (cliff > 0.5)
con = (lith >= 2) & ok & (ndvi > 0.75) & (mu > 25)
A_r = np.median(rgbn[bare], 0); A_c = np.median(rgbn[con], 0)
print("rock member (HLS rgbn)", A_r.round(4), "cells", int(bare.sum()))
print("conifer member (HLS rgbn)", A_c.round(4), "cells", int(con.sum()))
box = (lat > 40.630) & (lat < 40.665) & (lon > -111.795) & (lon < -111.755)
c1 = q & (cliff > 0.2) & box & (ndvi > 0.0)
x = rgbn[c1]
print("class-1-like cells in box", int(c1.sum()), "mean rgbn", x.mean(0).round(4), "ndvi", ndvi[c1].mean().round(3), "field f", f[c1].mean().round(3))
for name, bands in (("rgb", [0, 1, 2]), ("rgbn", [0, 1, 2, 3]), ("rn", [0, 3])):
    E = np.stack([A_r[bands], A_c[bands]], 1)
    ab = np.clip(np.linalg.lstsq(E, x[:, bands].T, rcond=None)[0], 0, None)
    s = np.clip(1 - ab.sum(0), 0, 1)
    res = np.sqrt(((E @ ab - x[:, bands].T) ** 2).mean())
    print(f"{name:5s} rock a {ab[0].mean():.3f}  conifer b {ab[1].mean():.3f}  shade s {s.mean():.3f}  "
          f"prop a/(a+b) {(ab[0] / np.maximum(ab.sum(0), 1e-6)).mean():.3f}  rms resid {res:.4f}")
# by cliff share
for lo, hi in ((0.2, 0.35), (0.35, 0.5), (0.5, 1.01)):
    m = (cliff[c1] >= lo) & (cliff[c1] < hi)
    E = np.stack([A_r, A_c], 1)
    ab = np.clip(np.linalg.lstsq(E, x[m].T, rcond=None)[0], 0, None)
    s = np.clip(1 - ab.sum(0), 0, 1)
    print(f"cliff {lo}-{hi}: n {int(m.sum())} rgbn a {ab[0].mean():.3f} b {ab[1].mean():.3f} s {s.mean():.3f} ndvi {ndvi[c1][m].mean():.3f} field f {f[c1][m].mean():.3f}")
