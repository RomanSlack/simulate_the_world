"""Matched photo / render camera signature on the bench/mountains views (camera-optics-0015).

For each view, the photo and a live-engine render at its solved pose (resized to the photo), the
render's luminance divided by the sky-band exposure ratio (ADR 0035 amendment 1). Measures:

  esf_10_90     ridgeline edge width, px: per column, the vertical profile across the skyline (photo:
                its own skyline from the bench sky mask; render: the DEM skyline), linear Y normalised
                from ground (0) to sky (1); 10-90% rise distance, median of columns with contrast
  esf_tail      ground-side excess near the ridge: normalised value at +3..+8 px minus +16..+30 px
                (veiling glare and lens flare spread sky light onto the ground just below the ridge)
  sky_noise     sky noise, display codes (G channel): MAD of the finest diagonal Haar detail / 0.6745
  sky_chroma_noise  the same on (B - G) and (R - G) over sky_noise
  sky_nps_slope log2 power ratio of the sky's noise spectrum, band 0.25-0.5 cyc/px over 0.06-0.12
                (white noise 0; demosaic and JPEG smoothing make it negative)
  ca_r_px, ca_b_px  lateral CA: radial magnification of R and B against G that best aligns their
                gradient magnitudes (r > 0.35 of the half-diagonal), as px at the corner
  vig_k         fit log(photo / render) = c + k r^2 on sky pixels (r = 1 at the half-diagonal):
                the photo's vignetting relative to the render's (the render has none)
  shadow_lift   p2 of region Y within 40 px below the skyline over p2 at 120-300 px below
  y_p5/50/95, c_by_l   region tone (exposure matched) and mean C* in L* bins 0-25-50-75-100

Usage: python photo_pairs.py VIEW RENDER.ppm [--json out.json]
"""
import argparse
import os
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image
from scipy import ndimage

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "bench/mountains"))
import score  # noqa: E402

LUM = np.array([0.2126, 0.7152, 0.0722])


def hh(x):
    h, w = (x.shape[0] // 2) * 2, (x.shape[1] // 2) * 2
    x = x[:h, :w]
    return (x[0::2, 0::2] - x[0::2, 1::2] - x[1::2, 0::2] + x[1::2, 1::2]) / 2


def skyline_rows(sky):
    """First non-sky row per column (sky connected to the top)."""
    H, W = sky.shape
    rows = np.full(W, -1)
    for x in range(W):
        col = sky[:, x]
        if col[0]:
            k = np.argmin(col)  # first False
            rows[x] = k if not col[k] else -1
    return rows


def esf(Y, rows, half=30):
    prof = []
    gy = np.abs(np.diff(Y, axis=0))
    for x, r0 in enumerate(rows):
        if r0 < half + 15 or r0 + half + 15 >= Y.shape[0]:
            continue
        # the image's own edge: the steepest vertical step within 12 px of the estimate
        r = r0 - 12 + int(np.argmax(gy[r0 - 12:r0 + 12, x])) + 1
        p = Y[r - half:r + half, x]
        s, g = p[: half - 8].mean(), p[half + 16: half + 30].mean()
        if abs(s - g) < 0.3 * max(s, g):
            continue
        prof.append((p - g) / (s - g))
    if len(prof) < 20:
        return None, None, 0
    P = np.median(np.array(prof), axis=0)[::-1]  # ground (0) -> sky (1), index 0 = deepest ground
    t = np.arange(len(P))

    def cross(v):
        k = np.argmax(P >= v)
        return t[k - 1] + (v - P[k - 1]) / (P[k] - P[k - 1]) if k > 0 else np.nan
    width = cross(0.9) - cross(0.1)
    # tail on the ground side: rows +3..+8 below the edge vs +16..+30 (P reversed: ground first)
    gside = P[: 30][::-1]  # index 0 = 1 px below the edge row
    tail = gside[3:9].mean() - gside[16:30].mean()
    return float(width), float(tail), len(prof)


def radial_scale(ch, ref, mask, rmin=0.35):
    H, W = ch.shape
    yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)
    cy, cx = (H - 1) / 2, (W - 1) / 2
    rmax = np.hypot(cx, cy)
    r = np.hypot(yy - cy, xx - cx) / rmax
    m = mask & (r > rmin)
    # both channels resampled at a quarter-pixel offset, so every candidate carries the same
    # interpolation blur (an unwarped channel would otherwise always win)
    gref = ndimage.gaussian_gradient_magnitude(ndimage.map_coordinates(ref, [yy + 0.25, xx + 0.25], order=1, mode="nearest"), 0.7)
    best = (-2, 0.0)
    for s in np.linspace(-0.003, 0.003, 25):
        warped = ndimage.map_coordinates(ch, [cy + (yy + 0.25 - cy) / (1 + s), cx + (xx + 0.25 - cx) / (1 + s)], order=1, mode="nearest")
        g = ndimage.gaussian_gradient_magnitude(warped, 0.7)
        c = np.corrcoef(g[m], gref[m])[0, 1]
        if c > best[0]:
            best = (c, s)
    return float(-best[1] * rmax)  # +: channel magnified relative to G (px at the corner)


def measure(rgb, Mreg, sky, rows, expo=1.0):
    lin = score.srgb_to_lin(rgb) / expo
    Y = lin @ LUM
    out = {}
    out["esf_10_90"], out["esf_tail"], out["esf_cols"] = esf(Y, rows)
    s = sky & ndimage.binary_erosion(sky, iterations=6)
    g = rgb[..., 1]
    hs = s[: (s.shape[0] // 2) * 2: 2, : (s.shape[1] // 2) * 2: 2]
    hs = hs[: hh(g).shape[0], : hh(g).shape[1]]
    if hs.sum() > 2000:
        def rstd(v):  # rms of the detail, structure (beyond 4 codes) left out: 8-bit codes quantise a MAD
            v = v[np.abs(v) < 4]
            return float(np.sqrt((v ** 2).mean()))
        n = rstd(hh(g)[hs])
        nc = rstd(np.concatenate([hh(rgb[..., 2] - g)[hs], hh(rgb[..., 0] - g)[hs]])) / np.sqrt(2)
        out["sky_noise"] = float(n)
        out["sky_chroma_noise"] = float(nc / max(n, 0.05))
        # noise spectrum on the biggest sky square
        ys, xs = np.nonzero(s)
        best = None
        for sz in (256, 128, 64):
            for y0 in range(0, s.shape[0] - sz, sz // 2):
                for x0 in range(0, s.shape[1] - sz, sz // 2):
                    if s[y0:y0 + sz, x0:x0 + sz].all():
                        best = (y0, x0, sz)
                        break
                if best: break
            if best: break
        if best:
            y0, x0, sz = best
            p = g[y0:y0 + sz, x0:x0 + sz].astype(np.float64)
            p = p - ndimage.gaussian_filter(p, 8)
            F = np.abs(np.fft.fft2(p * np.outer(np.hanning(sz), np.hanning(sz)))) ** 2
            f = np.hypot(*np.meshgrid(np.fft.fftfreq(sz), np.fft.fftfreq(sz)))
            hi = F[(f > 0.25) & (f <= 0.5)].mean()
            lo = F[(f > 0.06) & (f <= 0.12)].mean()
            out["sky_nps_slope"] = float(np.log2(hi / lo))
            out["sky_square"] = sz
    m = np.ones(g.shape, bool)
    if os.environ.get("CO15_NO_CA"):
        m = None
    if m is not None:
      out["ca_r_px"] = radial_scale(rgb[..., 0].astype(np.float32), g.astype(np.float32), m)
      out["ca_b_px"] = radial_scale(rgb[..., 2].astype(np.float32), g.astype(np.float32), m)
    # shadow lift near the sky
    H = Y.shape[0]
    rr = np.arange(H)[:, None] - np.where(rows >= 0, rows, H)[None, :]
    near = Mreg & (rr > 2) & (rr < 40)
    far = Mreg & (rr > 120) & (rr < 300)
    if near.sum() > 500 and far.sum() > 500:
        out["shadow_lift"] = float(np.percentile(Y[near], 2) / max(np.percentile(Y[far], 2), 1e-6))
    yr = Y[Mreg]
    out["y_p5"], out["y_p50"], out["y_p95"] = [float(np.percentile(yr, q)) for q in (5, 50, 95)]
    L, A, B = (lambda l: l)(lab3(lin[Mreg] * 1.0))
    C = np.hypot(A, B)
    out["c_by_l"] = [float(C[(L >= a) & (L < a + 25)].mean()) if ((L >= a) & (L < a + 25)).sum() > 200 else None for a in (0, 25, 50, 75)]
    return out


def lab3(lin):
    M = np.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]])
    xyz = lin @ M.T / np.array([0.95047, 1.0, 1.08883])
    f = np.where(xyz > 0.008856, np.cbrt(xyz), 7.787 * xyz + 16 / 116)
    return 116 * f[..., 1] - 16, 500 * (f[..., 0] - f[..., 1]), 200 * (f[..., 1] - f[..., 2])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("view")
    ap.add_argument("renders", nargs="+")
    ap.add_argument("--json")
    a = ap.parse_args()
    V = json.loads((ROOT / "bench/mountains/views.json").read_text())[a.view]
    V["photo_path"] = str(score.DATA / V["photo"])
    ph = np.asarray(Image.open(V["photo_path"]).convert("RGB")).astype(np.float64)
    H, W = ph.shape[:2]
    M, sky, wires = score.region(V, ph)
    dp = score.DATA / "derived/bench/mountains" / f"{a.view}_dist.npy"
    dist = np.load(dp).astype(np.float64) if dp.exists() else None
    demsky = ~np.isfinite(dist) if dist is not None else sky
    if dist is not None:
        M &= ~ndimage.binary_dilation(demsky, iterations=3)
    # skylines: photo from its own sky mask, renders from the DEM sky (same pose)
    psky = (sky | demsky) & ~wires
    res = {"view": a.view}
    prow = skyline_rows(ndimage.binary_opening(psky, iterations=2))
    rrow = skyline_rows(demsky)
    res["photo"] = measure(ph, M, psky & demsky, prow)
    for rp in a.renders:
        rd = np.asarray(Image.open(rp).convert("RGB").resize((W, H), Image.LANCZOS)).astype(np.float64)
        band = ndimage.binary_dilation(M, structure=np.ones((121, 1))) & ~M & sky & demsky & ~wires
        expo = float(np.median(score.srgb_to_lin(rd[band]) @ LUM) / np.median(score.srgb_to_lin(ph[band]) @ LUM)) if band.sum() > 500 else 1.0
        r = measure(rd, M, demsky & sky, rrow, expo)
        r["exposure_sky_ratio"] = expo
        # vignetting relative to the render, on shared sky pixels
        s = ndimage.binary_erosion(psky & demsky, iterations=4)
        if s.sum() > 2000:
            yy, xx = np.nonzero(s)
            rr2 = ((xx - W / 2) ** 2 + (yy - H / 2) ** 2) / ((W / 2) ** 2 + (H / 2) ** 2)
            lr = np.log((score.srgb_to_lin(ph[s]) @ LUM + 1e-4) / (score.srgb_to_lin(rd[s]) @ LUM + 1e-4))
            A = np.stack([np.ones_like(rr2), rr2], 1)
            c = np.linalg.lstsq(A, lr, rcond=None)[0]
            r["vig_k"] = float(c[1])
            r["vig_r2_range"] = [float(rr2.min()), float(rr2.max())]
        res[rp] = r
    def r4(x):
        if isinstance(x, dict): return {k: r4(v) for k, v in x.items()}
        if isinstance(x, list): return [r4(v) for v in x]
        if isinstance(x, float): return round(x, 4)
        return x
    res = r4(res)
    print(json.dumps(res, indent=1))
    if a.json:
        json.dump(res, open(a.json, "w"), indent=1)


if __name__ == "__main__":
    main()
