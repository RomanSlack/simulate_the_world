"""Dark-end decomposition for a bench/mountains view (geology-0008 follow-up, the lead's vv014 p5 question).

Classes from the stand's debug 11 render at the same pose (STW_STAND_DEBUG=11 bench/mountains/render.sh
VIEW DIR): lit crown (white), self-shadowed crown (red), lit gap (blue), shadowed gap (green), the
rest. Colours pass the frame's haze and tone map, so the split is by thresholds, not exact. The beauty
render is exposure-matched on the sky band above the ridge (ADR 0035 amendment 1). Prints each class's
share and median Y, then the p5 / p25 / p50 ratios after scaling one class at a time: these are
sensitivities, not measured shares.

  python bench/mountains/dark_gap.py VIEW BEAUTY.ppm DEBUG11.ppm
"""
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image
from scipy import ndimage

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import score  # noqa: E402

view, beauty, dbg = sys.argv[1:4]
V = json.loads((HERE / "views.json").read_text())[view]
V["photo_path"] = str(score.DATA / V["photo"])
ph = np.asarray(Image.open(V["photo_path"]).convert("RGB")).astype(float)
H, W = ph.shape[:2]
M, sky, wires = score.region(V, ph)
dist = np.load(score.DATA / "derived/bench/mountains" / f"{view}_dist.npy")
M &= np.isfinite(dist)
if V.get("neutral"):
    ph = score.white_balance(ph, V["neutral"])[0]
L = np.array([0.2126, 0.7152, 0.0722])


def ld(p):
    return np.asarray(Image.open(p).convert("RGB").resize((W, H))).astype(float)


Yp = score.srgb_to_lin(ph) @ L
Yb = score.srgb_to_lin(ld(beauty)) @ L
band = ndimage.binary_dilation(M, structure=np.ones((121, 1))) & ~M & sky & ~np.isfinite(dist)
ex = np.median(Yb[band]) / np.median(Yp[band])
Yb = Yb / ex
d = ld(dbg)
r, g, b = d[..., 0], d[..., 1], d[..., 2]
C = {"lit_crown": d.min(2) > 170, "shadow_crown": (r > 150) & (g < 110) & (b < 110),
     "lit_gap": (b > 150) & (r < 110) & (g < 140), "shadow_gap": (g > 150) & (r < 140) & (b < 120)}
P = np.percentile(Yp[M], [5, 25, 50])
print(f"{view}: exposure {ex:.3f}")
for k, m in C.items():
    print(f"  {k:13s} share {(m & M).sum() / M.sum():.2f}  median Y {np.median(Yb[m & M]):.3f}")


def rep(name, x):
    q = np.percentile(x[M], [5, 25, 50])
    print(f"  {name:42s} p5/p25/p50 ratio " + " / ".join(f"{a / c:.2f}" for a, c in zip(q, P)))


rep("as rendered (exposure-matched)", Yb)
for name, cls, k in [("shadowed gaps x0.5 (sky light in shadow)", ["shadow_gap"], 0.5),
                     ("crowns x0.7 (tree albedo)", ["lit_crown", "shadow_crown"], 0.7)]:
    x = Yb.copy()
    for c in cls:
        x[C[c]] *= k
    rep(name, x)
