"""Dark-object test of a bench/mountains view (trees-conifer-0031 follow-up, the lead's vv014 dark end).

Physics floor: nothing at distance d can look darker than the air in front of it (path radiance).
Per distance bin, in units of the sky band score.py exposure-matches on (ADR 0035 amendment 1): the
photo's darkest pixels (p0.5, p5), the render's p5, and the engine's path radiance alone (median over
stand pixels of a STW_STAND_DEBUG=12 render, where the stand is black). A photo floor far below the
path radiance means the photo's encoding (camera tone curve, edits) is not what score.py's sRGB decode
assumes. Then the region's percentile ratios under a black-point model of the photo,
photo' = b + (1 - b) photo (sky band kept at 1), for a few b.

  python bench/mountains/dark_object.py VIEW BEAUTY DEBUG11 DEBUG12 [OVERLAY.jpg]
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

view, beauty, dbg11, dbg12 = sys.argv[1:5]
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


yp = score.srgb_to_lin(ph) @ LUM
# floor statistic on a 9 px grey closing: thin dark things the region mask misses (wires, poles,
# branch tips against the ridge) are not terrain at the bin's distance; wide shadows survive it
ypc = ndimage.grey_closing(yp, size=(9, 9))
yr = score.srgb_to_lin(load(beauty)) @ LUM
yd = score.srgb_to_lin(load(dbg12)) @ LUM
# stand pixels are black in debug 12 (path <= beauty drops the few that are not)
stand = (np.abs(load(dbg11) - load(beauty)).max(-1) > 40) & M  # debug 11 recoloured it (non-stand pixels keep the beauty colour)
sp, sr = np.median(yp[band]), np.median(yr[band])
print(f"{view}: sky band Y photo {sp:.4f}, render {sr:.4f}; all values below over the band")
km = dist / 1000
print("  d km      share  photo p0.5  closed p0.5  photo p5  render p5  engine path p5/p50")
edges = [0.5, 1, 1.5, 2, 2.5, 3, 3.5, 4, 5, 6, 8, 10, 12, 14, 16, 20, 25, 30]
for lo, hi in zip(edges[:-1], edges[1:]):
    m = M & (km >= lo) & (km < hi)
    if m.sum() < 2000:
        continue
    ms = m & stand & (yd <= 1.02 * yr)
    pth = np.percentile(yd[ms], [5, 50]) / sr if ms.sum() > 500 else [float("nan")] * 2
    print(f"  {lo:4.1f}-{hi:4.1f}  {m.sum() / M.sum():5.2f}  {np.percentile(yp[m], 0.5) / sp:10.4f}  {np.percentile(ypc[m], 0.5) / sp:11.4f}"
          f"  {np.percentile(yp[m], 5) / sp:8.4f}  {np.percentile(yr[m], 5) / sr:9.4f}  {pth[0]:8.4f} / {pth[1]:.4f}")
if len(sys.argv) > 5:  # OVERLAY.jpg: each bin's darkest 0.5% in magenta, to check they are terrain at that distance
    ov = ph.astype(np.uint8).copy()
    for lo, hi in zip(edges[:-1], edges[1:]):
        m = M & (km >= lo) & (km < hi)
        if m.sum() >= 2000:
            ov[m & (ypc <= np.percentile(ypc[m], 0.5))] = [255, 0, 255]
    Image.fromarray(ov).resize((960, int(960 * H / W))).save(sys.argv[5], quality=85)
ms = stand & (yd <= 1.02 * yr)
v1, v2 = (yp[ms] / sp < yd[ms] / sr).mean(), (ypc[ms] / sp < yd[ms] / sr).mean()
print(f"  per pixel, stand pixels: photo darker than the engine's path radiance there: {v1:.3f} (closed {v2:.3f}); "
      f"photo / path p1 {np.percentile((yp[ms] / sp) / np.maximum(yd[ms] / sr, 1e-6), 1):.2f}")
xp, xr = yp[M] / sp, yr[M] / sr
print("  black-point model of the photo: render / photo' ratios")
for b in (0.0, 0.02, 0.04, 0.06, 0.08):
    q = b + (1 - b) * xp
    r = [np.percentile(xr, k) / np.percentile(q, k) for k in (5, 25, 50, 95)]
    print(f"  b {b:.2f}: p5 {r[0]:.2f}  p25 {r[1]:.2f}  p50 {r[2]:.2f}  p95 {r[3]:.2f}")
