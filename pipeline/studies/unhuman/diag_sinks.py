"""Diagnostic: where are the closed depressions in the reconstructions, and how deep."""
import sys
from pathlib import Path

import numpy as np
from scipy import ndimage as ndi
from skimage.morphology import reconstruction

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from common import WORK  # noqa: E402

d = np.load(WORK / "unhuman/quarry_recon.npz")
mask = d["mask"]
for name in ("today", "a"):
    z = d[name].astype(np.float64)
    seed = z.copy()
    seed[1:-1, 1:-1] = z.max()
    filled = reconstruction(seed, z, method="erosion")
    dep = filled - z
    lab, n = ndi.label((dep > 0.5) & mask)
    sizes = ndi.sum(np.ones_like(dep), lab, range(1, n + 1))
    vols = ndi.sum(dep, lab, range(1, n + 1))
    big = np.argsort(vols)[::-1][:5]
    for i in big:
        ys, xs = np.nonzero(lab == i + 1)
        print(name, "depression", int(sizes[i]), "m2", round(float(vols[i])), "m3", "max depth", round(float(dep[lab == i + 1].max()), 1),
              "centre row/col", int(ys.mean()), int(xs.mean()), "touches mask edge", bool((ndi.binary_dilation(lab == i + 1) & ~mask).any()))
