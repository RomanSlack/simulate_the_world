#!/usr/bin/env python3
"""Hand-off check (grass-0004): mean colour of the same ground patch across the distance
sweep (herb_shots.sh sNN views: one ground point seen at pitch -20 from NN m, fov 20).
handoff.py DIR [names...]  -> per view: CIELAB mean of the centre crop (20 % x 20 %),
plus the max pairwise delta E. Rule 4: the explicit (< 60 m) and aggregate (> 90 m)
views of one patch keep one mean."""
import sys, itertools
import numpy as np
from PIL import Image
sys.path.insert(0, __file__.rsplit("/", 1)[0])
from herb_stats import lin, lab, M
d = sys.argv[1]
names = sys.argv[2:] or ["s40", "s75", "s110"]
labs = {}
for n in names:
    a = np.asarray(Image.open(f"{d}/{n}.png").convert("RGB"), dtype=np.float64)
    h, w, _ = a.shape
    c = lin(a[int(0.4 * h):int(0.6 * h), int(0.4 * w):int(0.6 * w)]).reshape(-1, 3).mean(0)
    labs[n] = lab(c[None, :])[0]
    print(n, " ".join(f"{v:6.1f}" for v in labs[n]), " Y %.4f" % (c @ M[1]))
de = max(np.linalg.norm(labs[a] - labs[b]) for a, b in itertools.combinations(names, 2))
print(f"max dE {de:.1f}")
