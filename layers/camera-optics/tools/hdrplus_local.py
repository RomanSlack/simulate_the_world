#!/usr/bin/env python3
"""Fit a local tone-mapping operator to the HDR+ RAW+JPEG pairs (camera-optics-0003, attempt 2).

    python3 -I hdrplus_local.py PAIRS_DIR OUT.json [--bv-min 7]

The phone's JPEG is local tone mapping (Hasinoff et al. 2016: exposure fusion of two synthetic
exposures), which a global curve cannot reproduce (attempt 1). Operator, in log2 luminance
relative to the engine's meter (l = log2(Y / meter)):

    b = base(l)                    edge-aware (bilateral grid, spatial sigma f * image height,
                                   range sigma r stops) or Gaussian (r = inf)
    out = T(b) + g * (l - b)       T piecewise linear in b (knots at whole stops -9..6),
                                   g one detail gain; fitted together by linear least squares
                                   on log2 of the JPEG's display luminance (white pixels left out)
    rgb = Y_out (1 + s (rgb_in / Y_in - 1))   s matches the JPEG's mean CIELAB chroma

(f, r) are chosen on the training half by pixel error; everything is reported on the held-out
half (same hash split as hdrplus_fit.py): pixel log2 luminance error, frame L* mean / p5 / p95,
mean chroma, and per Laplacian band the output's log contrast over the JPEG's.
"""
import json
import os
import sys

import numpy as np
from scipy import ndimage

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from hdrplus_fit import YW, engine_dorf, frame_stats, is_test, lab, meter  # noqa: E402

KNOTS = np.arange(-9.0, 6.01, 1.0)


def bands(ly, levels=5):
    out, cur = [], ly
    for k in range(levels):
        low = ndimage.gaussian_filter(cur, 2.0 ** k)
        out.append(cur - low)
        cur = low
    return out


GRID_L0 = -12.0  # lower edge of the range axis (log2 of the metered level); same on the GPU


def bilateral_grid(l, sigma_px, sigma_r):
    """Edge-aware blur of l (Chen, Paris and Durand 2007 bilateral grid): splat each pixel into
    the nearest (y / s, x / s, (l - L0) / r) cell, blur the grid with [1, 2, 1] / 4 along each
    axis, slice trilinearly. Exactly what `optics.slang` does."""
    if sigma_px > 1e4:  # global: one base for the frame
        return np.full_like(l, l.mean())
    if not np.isfinite(sigma_r):
        return ndimage.gaussian_filter(l, sigma_px, mode="nearest")
    h, w = l.shape
    l = np.clip(l, GRID_L0, -GRID_L0)
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float64)
    gy, gx, gz = (yy + 0.5) / sigma_px, (xx + 0.5) / sigma_px, (l - GRID_L0) / sigma_r
    shape = (int(np.ceil(h / sigma_px)) + 2, int(np.ceil(w / sigma_px)) + 2, int(np.ceil(-2 * GRID_L0 / sigma_r)) + 2)
    num = np.zeros(shape)
    den = np.zeros(shape)
    iy, ix, iz = np.floor(gy).astype(int) + 1, np.floor(gx).astype(int) + 1, np.floor(gz).astype(int) + 1
    np.add.at(num, (iy, ix, iz), l)
    np.add.at(den, (iy, ix, iz), 1.0)
    k = np.array([0.25, 0.5, 0.25])
    for ax in range(3):
        num = ndimage.convolve1d(num, k, axis=ax, mode="constant")
        den = ndimage.convolve1d(den, k, axis=ax, mode="constant")
    # Cell i covers [i - 1, i) in grid units (offset 1); its centre is at i - 0.5.
    co = np.stack([gy + 0.5, gx + 0.5, gz + 0.5])
    n = ndimage.map_coordinates(num, co, order=1)
    d = ndimage.map_coordinates(den, co, order=1)
    return n / np.maximum(d, 1e-9)


def hat_basis(b):
    """Piecewise-linear (hat function) basis of b on KNOTS, clamped at the ends."""
    b = np.clip(b, KNOTS[0], KNOTS[-1])
    out = np.zeros(b.shape + (KNOTS.size,))
    i = np.minimum(np.floor(b - KNOTS[0]).astype(int), KNOTS.size - 2)
    t = b - KNOTS[i]
    np.put_along_axis(out, i[..., None], (1 - t)[..., None], -1)
    np.put_along_axis(out, (i + 1)[..., None], t[..., None], -1)
    return out


def prepare(s, f, r):
    yi = s["lin"] @ YW
    l = np.log2(np.maximum(yi / s["m"], 2.0 ** -14))
    b = bilateral_grid(l, f * l.shape[0], r)
    return l, b


def apply(s, l, b, T, g, sat):
    lo = hat_basis(b) @ T + g * (l - b)
    y = np.minimum(2.0 ** lo, 1.0)
    yi = np.maximum(s["lin"] @ YW, 1e-12)
    rgb = y[..., None] * (1 + sat * (s["lin"] / yi[..., None] - 1))
    return np.clip(rgb, 0, 1), lo


def fit_tg(scenes, f, r, rng):
    A, y = [], []
    for s in scenes:
        l, b = prepare(s, f, r)
        yo = s["out"] @ YW
        ok = s["ok"] & (s["out"].max(-1) < 0.99) & (yo > 1e-4)
        idx = np.flatnonzero(ok)
        idx = rng.choice(idx, min(4000, idx.size), replace=False)
        A.append(np.concatenate([hat_basis(b.ravel()[idx]), (l - b).ravel()[idx, None]], 1))
        y.append(np.log2(yo.ravel()[idx]))
    A, y = np.concatenate(A), np.concatenate(y)
    reg = 1e-3 * np.eye(A.shape[1])
    x = np.linalg.solve(A.T @ A + reg, A.T @ y)
    T, g = x[:-1], x[-1]
    # Knots without data: slope 1 below the lowest supported knot, flat above the highest.
    sup = np.flatnonzero(A[:, :-1].sum(0) > 50)
    lo_k, hi_k = sup[0], sup[-1]
    T[:lo_k] = T[lo_k] - (KNOTS[lo_k] - KNOTS[:lo_k])
    T[hi_k + 1:] = T[hi_k]
    T = np.minimum(np.maximum.accumulate(T), 0.0)  # monotonic, at most white
    return T, float(g)


def fit_match(scenes, f, r):
    """Distribution matching instead of least squares (least squares shrinks the prediction
    towards the mean wherever the JPEG varies in ways the input does not explain: noise,
    sharpening, registration). T: median of the JPEG's own base, base(l_jpeg), in bins of
    the input base b. g: median ratio of detail amplitude, std(l_jpeg - base(l_jpeg)) over
    std(l - b), per scene."""
    bs, bj, gs = [], [], []
    for s in scenes:
        l, b = prepare(s, f, r)
        yo = s["out"] @ YW
        lj = np.log2(np.maximum(yo, 2.0 ** -14))
        b_j = bilateral_grid(lj, f * lj.shape[0], r)
        ok = s["ok"]
        bs.append(b[ok])
        bj.append(b_j[ok])
        gs.append(np.std((lj - b_j)[ok]) / np.std((l - b)[ok]))
    bs, bj = np.concatenate(bs), np.concatenate(bj)
    T = np.full(KNOTS.size, np.nan)
    for i, k in enumerate(KNOTS):
        sel = np.abs(bs - k) < 0.5
        if sel.sum() > 200:
            T[i] = np.median(bj[sel])
    sup = np.flatnonzero(~np.isnan(T))
    T[: sup[0]] = T[sup[0]] - (KNOTS[sup[0]] - KNOTS[: sup[0]])
    T[sup[-1] + 1:] = T[sup[-1]]
    T = np.interp(KNOTS, KNOTS[~np.isnan(T)], T[~np.isnan(T)])
    T = np.minimum(np.maximum.accumulate(T), 0.0)
    return T, float(np.median(gs))


def score(scenes, f, r, T, g, sat):
    errs, rows = [], []
    for s in scenes:
        l, b = prepare(s, f, r)
        rgb, lo = apply(s, l, b, T, g, sat)
        yo = s["out"] @ YW
        ok = s["ok"] & (yo > 1e-4)
        errs.append(float(np.median(np.abs(np.log2(np.maximum(rgb @ YW, 1e-6)) - np.log2(yo))[ok])))
        # Contrast per band in CIE L* (what a viewer sees; log luminance overweights noise in
        # the deepest shadows).
        lj, lp, ld = (lab(x)[..., 0] for x in (s["out"], rgb, engine_dorf(s["lin"], s["m"])))
        rows.append(dict(name=s["name"], err=errs[-1], profile=frame_stats(rgb), jpeg=frame_stats(s["out"]),
                         band_ratio=[float(np.std(a) / np.std(c)) for a, c in zip(bands(lp), bands(lj))],
                         band_ratio_dorf=[float(np.std(a) / np.std(c)) for a, c in zip(bands(ld), bands(lj))],
                         engine_dorf=frame_stats(engine_dorf(s["lin"], s["m"]))))
    return float(np.median(errs)), rows


def fit_sat(scenes, f, r, T, g):
    ss = np.arange(0.8, 2.01, 0.05)
    best = []
    for s in scenes:
        l, b = prepare(s, f, r)
        c = [frame_stats(apply(s, l, b, T, g, k)[0])["C_mean"] for k in ss]
        best.append(float(np.interp(frame_stats(s["out"])["C_mean"], c, ss)))
    return float(np.median(best))


def main():
    pairs, dst = sys.argv[1], sys.argv[2]
    bv_min = float(sys.argv[sys.argv.index("--bv-min") + 1]) if "--bv-min" in sys.argv else 7.0
    scenes = []
    for fn in sorted(os.listdir(pairs)):
        if not fn.endswith(".npz"):
            continue
        z = np.load(os.path.join(pairs, fn))
        if float(z["corr"]) < 0.75 or float(z["bv"]) < bv_min:
            continue
        lin = z["lin"].astype(np.float64)
        ok = (z["clipped"] < 0.01) & (lin.min(-1) > 0)
        if ok.mean() < 0.3:
            continue
        scenes.append(dict(name=fn[:-4], lin=lin, out=z["out"].astype(np.float64), ok=ok, m=meter(lin @ YW)))
    train = [s for s in scenes if not is_test(s["name"])]
    test = [s for s in scenes if is_test(s["name"])]
    rng = np.random.default_rng(1)
    print(len(train), "train", len(test), "test", flush=True)
    results = []
    for f in (() if "--match" in sys.argv or "--best" in sys.argv else (1e3, 0.03, 0.06, 0.12, 0.25)):
        for r in ((np.inf,) if f > 100 else (0.5, 1.0, np.inf)):
            T, g = fit_tg(train, f, r, rng)
            e, _ = score(train, f, r, T, g, 1.0)
            results.append(dict(f=f, r=r, T=T.tolist(), g=g, train_err=e))
            print(f"f {f} r {r}: g {g:.3f} train median |dlog2 Y| {e:.3f}", flush=True)
    results = results or [dict(f=0.25, r=0.5, T=[0.0] * KNOTS.size, g=1.0, train_err=0.0)]
    best = min(results, key=lambda x: x["train_err"])
    f, r, T, g = best["f"], best["r"], np.array(best["T"]), best["g"]
    if "--best" in sys.argv:  # reuse a previous least-squares search result
        b0 = json.load(open(sys.argv[sys.argv.index("--best") + 1]))["best"]
        f, r, T, g = b0["f"], b0["r"], np.array(b0["T"]), b0["g"]
    if "--match" in sys.argv:
        f, r = float(sys.argv[sys.argv.index("--match") + 1]), 0.5
        T, g = fit_match(train, f, r)
        print("matched: f", f, "r", r, "g", round(g, 3), flush=True)
    sat = fit_sat(train, f, r, T, g)
    e, rows = score(test, f, r, T, g, sat)
    keys = ["L_mean", "L_p5", "L_p95", "C_mean"]
    med = {m: {k: float(np.median([x[m][k] for x in rows])) for k in keys} for m in ("jpeg", "engine_dorf", "profile")}
    aerr = {m: {k: float(np.median([abs(x[m][k] - x["jpeg"][k]) for x in rows])) for k in keys} for m in ("engine_dorf", "profile")}
    out = dict(best=dict(f=f, r=r if np.isfinite(r) else None, knots=KNOTS.tolist(), T=T.tolist(), g=g, saturation=sat),
               heldout=dict(n=len(rows), pixel_err=e, median=med, median_abs_err=aerr,
                            band_ratio=np.median([x["band_ratio"] for x in rows], 0).tolist(),
                            band_ratio_dorf=np.median([x["band_ratio_dorf"] for x in rows], 0).tolist(), rows=rows),
               search=[{k: (v if not isinstance(v, float) or np.isfinite(v) else None) for k, v in x.items() if k != "T"} for x in results])
    json.dump(out, open(dst, "w"), indent=1)
    print("best", dict(f=f, r=r, g=round(g, 3), sat=round(sat, 3)), "T", np.round(T, 2).tolist())
    print("held-out pixel median |dlog2 Y|", round(e, 3))
    for m in ("jpeg", "engine_dorf", "profile"):
        print(" ", m, {k: round(v, 1) for k, v in med[m].items()}, {k: round(v, 1) for k, v in aerr.get(m, {}).items()})
    print("  band contrast / JPEG (fine..coarse): profile", np.round(out["heldout"]["band_ratio"], 3).tolist(),
          "dorf", np.round(out["heldout"]["band_ratio_dorf"], 3).tolist())


if __name__ == "__main__":
    main()
