"""Crown clumping, photo vs render, on a view's forested slopes (owner: "the trees are too speckly;
in real life they are more clumped").

Region: the forest class of class_gaps.py (stand share over 0.5, rock share under 0.2) within a
distance band (default 2 to 5 km), the same pixels in photo and render. Crown mask, the same rule on
both images: log Y more than T (0.25) below its local median over a disk of 15 m on the ground
(crowns are the dark objects on these sunlit slopes), so exposure and haze drop out. Per image:
  dark      crown-mask share
  iso_n     share of crown components that are single isolated crowns (area under 30 m^2, a crown
            of about 6 m; pixel areas scaled to m^2 with the pair's distance)
  iso_a     share of crown-mask area in those
  big_a     share of crown-mask area in components over 300 m^2 (groups of about ten crowns)
  lac_X     lacunarity of the crown mask at a box of X m (gliding box, 1 + var/mean^2 of the box
            share; higher = clumpier, gappier)
  g_X       pair correlation of the mask at X m: autocorrelation / dark^2 (1 = Poisson; above 1 =
            crowns sit near crowns)
  gap_X     share of the region further than X m from any crown (open gaps)

  python bench/mountains/clumping.py VIEW BEAUTY ROCKCOV DEBUG11 [BEAUTY2 ...] [--near 2000 --far 5000] [--crops OUT.png]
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

args = sys.argv[1:]
opt = {}
for k in ("--near", "--far", "--crops"):
    if k in args:
        i = args.index(k)
        opt[k] = args[i + 1]
        del args[i:i + 2]
view, beauty, rockcov, dbg11 = args[:4]
extra = args[4:]
near, far = float(opt.get("--near", 2000)), float(opt.get("--far", 5000))
import os
WIN, T = float(os.environ.get("CLUMP_WIN", 40)), float(os.environ.get("CLUMP_T", 0.25))
V = json.loads((HERE / "views.json").read_text())[view]
V["photo_path"] = str(score.DATA / V["photo"])
ph = np.asarray(Image.open(V["photo_path"]).convert("RGB")).astype(np.float64)
H, W = ph.shape[:2]
M, sky, wires = score.region(V, ph)
dist = np.load(score.DATA / "derived/bench/mountains" / f"{view}_dist.npy").astype(np.float64)
M &= ~ndimage.binary_dilation(~np.isfinite(dist), iterations=3)
LUM = np.array([0.2126, 0.7152, 0.0722])
rad = np.radians(V["pose"]["fov_v_deg"]) / H  # rad per px


def load(p):
    return np.asarray(Image.open(p).convert("RGB").resize((W, H), Image.LANCZOS)).astype(np.float64)


bit = (load(rockcov)[..., 0] > 170).astype(float)
rf = ndimage.uniform_filter(bit, 9)
sf = ndimage.uniform_filter(((np.abs(load(dbg11) - load(beauty)).max(-1) > 40)).astype(float), 9)
d = np.where(np.isfinite(dist), dist, 0.0)
REG = os.environ.get("CLUMP_REGION", "forest")
if REG == "sparse":  # the stand over rock (class 1) and the hand-off: rock share 0.2 and up, any stand
    R = M & (sf > 0.1) & (rf >= 0.2) & (d >= near) & (d <= far)
else:
    R = M & (sf > 0.5) & (rf < 0.2) & (d >= near) & (d <= far)
R = ndimage.binary_erosion(R, iterations=4)
mpp = float(np.median(d[R])) * rad  # m per px at the band's median distance
px = lambda m: max(int(round(m / mpp)), 1)  # noqa: E731


def crowns(rgb):
    ly = np.log(np.maximum(score.srgb_to_lin(rgb) @ LUM, 1e-4))
    med = ndimage.median_filter(ly[::2, ::2], size=px(WIN) + 1)
    med = ndimage.zoom(med, 2, order=1)[:H, :W]
    return (ly < med - T) & R


def metrics(c):
    out = {"dark": c.sum() / R.sum()}
    lab, n = ndimage.label(c)
    if n == 0:
        return out
    area_px = np.bincount(lab.ravel())[1:]
    # pixel area in m^2 at each component's own distance
    dmean = ndimage.mean(d, lab, np.arange(1, n + 1))
    area = area_px * (dmean * rad) ** 2
    iso = area < 30.0
    out["iso_n"] = iso.mean()
    out["iso_a"] = area[iso].sum() / area.sum()
    out["big_a"] = area[area > 300.0].sum() / area.sum()
    cf = c.astype(float)
    rr = R.astype(float)
    for bm in (10, 20, 40):
        b = px(bm)
        s = ndimage.uniform_filter(cf, b)
        w = ndimage.uniform_filter(rr, b)
        v = (w > 0.99) & R
        if v.sum() > 100:
            q = s[v]
            out[f"lac_{bm}"] = 1.0 + q.var() / max(q.mean() ** 2, 1e-9)
    # pair correlation by FFT (masked): g(r) = <c c(r)> / (<c>^2) over pairs inside R
    F = lambda a: np.fft.rfft2(a, s=(2 * H, 2 * W))  # noqa: E731
    cc = np.fft.irfft2(F(cf) * np.conj(F(cf)), s=(2 * H, 2 * W))
    rrr = np.fft.irfft2(F(rr) * np.conj(F(rr)), s=(2 * H, 2 * W))
    yy, xx = np.meshgrid(np.fft.fftfreq(2 * H) * 2 * H, np.fft.fftfreq(2 * W) * 2 * W, indexing="ij")
    rpx = np.hypot(yy, xx)
    p0 = out["dark"]
    for gm in (5, 10, 20, 40):
        ring = np.abs(rpx - px(gm)) < 0.75
        num = cc[ring].sum()
        den = rrr[ring].sum()
        out[f"g_{gm}"] = (num / max(den, 1)) / max(p0 * p0, 1e-9)
    edt = ndimage.distance_transform_edt(~c)
    for gm in (10, 20):
        out[f"gap_{gm}"] = (edt[R] > px(gm)).mean()
    return out


keys = ["dark", "iso_n", "iso_a", "big_a", "lac_10", "lac_20", "lac_40", "g_5", "g_10", "g_20", "g_40", "gap_10", "gap_20"]
P = metrics(crowns(ph))
print(f"{view} {REG} {near / 1000:.0f}-{far / 1000:.0f} km: {R.sum()} px, {mpp:.2f} m/px at the median distance")
print("  " + "".join(k.rjust(8) for k in ["image"] + keys))
print("  " + "photo".rjust(8) + "".join(f"{P.get(k, float('nan')):8.3f}" for k in keys))
rows = []
for rp in [beauty] + extra:
    rd = load(rp)
    Q = metrics(crowns(rd))
    rows.append((rp, rd))
    print("  " + Path(rp).parent.name[-8:].rjust(8) + "".join(f"{Q.get(k, float('nan')):8.3f}" for k in keys))
if "--crops" in opt:
    ys, xs = np.nonzero(R)
    cy, cx = int(np.median(ys)), int(np.median(xs))
    h2, w2 = 180, 320
    sl = (slice(max(cy - h2, 0), cy + h2), slice(max(cx - w2, 0), cx + w2))
    tiles = [ph[sl]] + [r[sl] for _, r in rows]
    Image.fromarray(np.concatenate(tiles, 1).astype(np.uint8)).save(opt["--crops"])
