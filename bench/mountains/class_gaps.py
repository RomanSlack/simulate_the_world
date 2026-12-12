"""Per-class gaps of a bench/mountains view, exposure-matched (trees-conifer-0031 follow-up: rank the vv014 gaps).

Classes come from the render at the same pose, so a class is "where the engine draws it", and the photo is
measured on the same pixels (a class mismatch shows as a gap, not as a separate number):
  rock     share of the --rock-coverage render's dithered bit (red over 170, slab_gap.py's threshold)
           over 9 x 9 px above 0.6
  forest   stand share (a STW_STAND_DEBUG=11 render differs from the beauty) over 0.5, rock share under 0.2
  handoff  rock share 0.2 to 0.6 with stand share over 0.2: the stand-to-rock hand-off
  other    the rest of the region (open stand ground, grass, mixed)
Per class, render / photo after dividing the render by the sky-band exposure ratio (ADR 0035 amendment 1):
Y p25 / p50 / p75, CIELAB a* and b* means (differences), and texture: std of log Y band-passed at 2-8 px
and 8-32 px (difference of Gaussians). Gap weight = |ln ratio| x the class's share of the region.

  python bench/mountains/class_gaps.py VIEW BEAUTY ROCKCOV DEBUG11 [BEAUTY2 ...]   (extra beauties: same masks)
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

view, beauty, rockcov, dbg11 = sys.argv[1:5]
extra = sys.argv[5:]
V = json.loads((HERE / "views.json").read_text())[view]
V["photo_path"] = str(score.DATA / V["photo"])
ph = np.asarray(Image.open(V["photo_path"]).convert("RGB")).astype(np.float64)
H, W = ph.shape[:2]
M, sky, wires = score.region(V, ph)
dist = np.load(score.DATA / "derived/bench/mountains" / f"{view}_dist.npy").astype(np.float64)
M &= ~ndimage.binary_dilation(~np.isfinite(dist), iterations=3)
band = ndimage.binary_dilation(M, structure=np.ones((121, 1))) & ~M & sky & ~np.isfinite(dist) & ~wires
LUM = np.array([0.2126, 0.7152, 0.0722])


def load(p):
    return np.asarray(Image.open(p).convert("RGB").resize((W, H), Image.LANCZOS)).astype(np.float64)


bit = (load(rockcov)[..., 0] > 170).astype(float)  # dithered: a local share, not a pixel mask
rf = ndimage.uniform_filter(bit, 9)
sf = ndimage.uniform_filter(((np.abs(load(dbg11) - load(beauty)).max(-1) > 40)).astype(float), 9)
classes = {"rock": M & (rf > 0.6), "forest": M & (sf > 0.5) & (rf < 0.2), "handoff": M & (rf >= 0.2) & (rf <= 0.6) & (sf > 0.2)}
classes["other"] = M & ~classes["rock"] & ~classes["forest"] & ~classes["handoff"]


def lab(rgb):
    lin = score.srgb_to_lin(rgb)
    xyz = lin @ np.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]]).T
    f = lambda t: np.where(t > 0.008856, np.cbrt(t), 7.787 * t + 16 / 116)  # noqa: E731
    fx, fy, fz = f(xyz[..., 0] / 0.9505), f(xyz[..., 1]), f(xyz[..., 2] / 1.089)
    return 500 * (fx - fy), 200 * (fy - fz)


def stats(rgb, e):
    y = (score.srgb_to_lin(rgb) @ LUM) / e
    ly = np.log(np.maximum(y, 1e-4))
    g = [ndimage.gaussian_filter(ly, s) for s in (1, 4, 16)]
    a, b = lab(rgb)
    out = {}
    for k, m in classes.items():
        if m.sum() < 500:
            continue
        out[k] = {"share": m.mean() / M.mean(), "Y": np.percentile(y[m], [25, 50, 75]), "a": a[m].mean(), "b": b[m].mean(),
                  "tex_2_8": (g[0] - g[1])[m].std(), "tex_8_32": (g[1] - g[2])[m].std()}
    return out


yp = score.srgb_to_lin(ph) @ LUM
P = stats(ph, 1.0)
for rp in [beauty] + extra:
    rd = load(rp)
    e = np.median((score.srgb_to_lin(rd) @ LUM)[band]) / np.median(yp[band])
    R = stats(rd, e)
    print(f"{view} {rp}: exposure (sky band) {e:.3f}")
    print(f"  {'class':8s} share  Y p25/p50/p75 ratio     a* diff  b* diff  tex 2-8  tex 8-32 (ratio)   worst |ln| x share")
    rows = []
    for k in P:
        p, r = P[k], R[k]
        yr = r["Y"] / p["Y"]
        t1, t2 = r["tex_2_8"] / p["tex_2_8"], r["tex_8_32"] / p["tex_8_32"]
        cand = {"Y_p25": yr[0], "Y_p50": yr[1], "Y_p75": yr[2], "tex_2_8": t1, "tex_8_32": t2}
        worst = max(cand, key=lambda q: abs(np.log(cand[q])))
        print(f"  {k:8s} {p['share']:5.2f}  {yr[0]:5.2f} {yr[1]:5.2f} {yr[2]:5.2f}   {r['a'] - p['a']:+7.1f}  {r['b'] - p['b']:+7.1f}"
              f"   {t1:6.2f}  {t2:7.2f}         {worst} {abs(np.log(cand[worst])) * p['share']:.3f}")
        rows += [(abs(np.log(v)) * p["share"], k, q, v) for q, v in cand.items()]
    print("  ranked (|ln ratio| x share):", ", ".join(f"{k} {q} {v:.2f} ({w:.3f})" for w, k, q, v in sorted(rows, reverse=True)[:6]))
