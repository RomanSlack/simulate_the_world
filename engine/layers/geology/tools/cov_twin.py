# CPU check of the placement mean on real sub-cell slopes (area weighted): level-23 samples
# of one height page set, the field's f/mu/sigma, the shader's formula with fully resolved noise.
import sys, numpy as np
sys.path.insert(0, "layers/geology/tools")
import build_rock as br
from scipy.stats import norm
d = np.load(br.OUT / "diag.npz")
import json
g = json.loads((br.HLS / "grid.json").read_text())
L = 23
r = 1 << (L - 18)
c = 64 // r
lev = br.HeightLevel(L)
rng = np.random.default_rng(1)
ws = float(sys.argv[1]) if len(sys.argv) > 1 else 2.0
zv = float(sys.argv[2]) if len(sys.argv) > 2 else 1.0
res = []
keys = [k for k in lev.dir if k[0] == 4]
rng.shuffle(keys)
for key in keys[:800]:
    h = lev.page(key)
    dx, dy = br.cell_metres(L, 4, key[1] * 64 + 32, key[2] * 64 + 32)
    b = 2
    gx = (h[b:b+64, b+1:b+65] - h[b:b+64, b-1:b+63]) / (2*dx)
    gy = (h[b+1:b+65, b:b+64] - h[b-1:b+63, b:b+64]) / (2*dy)
    s = np.degrees(np.arctan(np.hypot(gx, gy)))
    blk = s.reshape(c, r, c, r).transpose(0, 2, 1, 3).reshape(c, c, r * r)
    fi0, fj0 = key[1]*c - g["ci0"], key[2]*c - g["cj0"]
    if fi0 < 0 or fj0 < 0 or fi0+c > g["ni"] or fj0+c > g["nj"]: continue
    f = d["f"][fj0:fj0+c, fi0:fi0+c]; mu = d["mu"][fj0:fj0+c, fi0:fi0+c]; sd = d["sd"][fj0:fj0+c, fi0:fi0+c]
    for j in range(c):
        for i in range(c):
            if not (0.02 < f[j, i] < 0.98): continue
            z = np.clip((blk[j, i] - mu[j, i]) / max(sd[j, i], 3.0), -4, 4)
            n = rng.standard_normal(r * r)
            v = ws*ws*zv + 1
            t = np.sqrt(v) * norm.ppf(1 - f[j, i])
            m = norm.cdf((ws*z + n - t) / np.sqrt(0.002*v))
            res.append((f[j, i], m.mean(), z.mean(), z.std()))
r = np.array(res)
print("ws", ws, "cells", len(r), "mean f %.3f mean cover %.3f  z mean %.3f z std %.3f" % (r[:,0].mean(), r[:,1].mean(), r[:,2].mean(), r[:,3].mean()))
for lo, hi in ((0, .1), (.1, .3), (.3, .6), (.6, 1)):
    k = (r[:,0] >= lo) & (r[:,0] < hi)
    if k.any(): print("  f %.1f-%.1f n %5d f %.3f cover %.3f" % (lo, hi, k.sum(), r[k,0].mean(), r[k,1].mean()))
