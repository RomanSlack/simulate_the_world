#!/usr/bin/env python3
"""Fit consumer camera rendering profiles from RAW+JPEG pairs (camera-optics-0003).

    python3 -I hdrplus_fit.py OUT.json LABEL=PAIRS_DIR [LABEL=PAIRS_DIR ...] [--bv-min 7]

Input: pair files from hdrplus_pairs.py (HDR+ phones) or rpu_pairs.py (raw.pixls.us cameras):
linear scene Rec.709 `lin` (white balanced) and the device's own JPEG in linear `out`.

Two curve definitions, both per channel, population median over daylight scenes (EXIF Bv >=
bv-min; one vote per scene):
  meter-relative: JPEG value against x = lin / meter, meter = the engine's (geometric mean of
                  the 5 to 95% luminance range). Needs no absolute scale: used for auto exposure.
  absolute:       JPEG value against the raw signal as a fraction of saturation (cameras only:
                  LibRaw scales the white level to 1). The camera's fixed tone curve, for
                  photo-matched renders at a photo's EXIF exposure; with it, `placement` = the
                  fraction of saturation where the camera's own exposure put the meter.
Then, on a held-out half of the scenes (split by a hash of the name), frame statistics
(CIELAB L* mean, p5, p95, mean chroma) of the JPEG, of the engine's camera before this task
(DoRF median, meter at 10.4% of saturation), and of the fitted profile, plus the saturation
scale s that makes the profile's chroma match the JPEG (fitted on the training half).
"""
import hashlib
import json
import os
import sys

import numpy as np

YW = np.array([0.2126729, 0.7151522, 0.0721750])
EDGES = np.arange(-9.0, 5.01, 0.25)
CENT = 0.5 * (EDGES[1:] + EDGES[:-1])
AEDGES = np.arange(-12.0, 0.01, 0.25)  # log2 fraction of saturation
ACENT = 0.5 * (AEDGES[1:] + AEDGES[:-1])
ISO_METER = 0.104  # ISO 2720 / 12232: metered level at q K / 78 of saturation


def meter(y):
    ly = np.sort(np.log2(np.maximum(y.ravel(), 1e-9)))
    n = ly.size
    return 2 ** ly[int(0.05 * n): int(0.95 * n)].mean()


def binned_median(lx, v, edges, cent, min_n=20):
    idx = np.digitize(lx, edges) - 1
    out = np.full(cent.size, np.nan)
    for i in range(cent.size):
        s = v[idx == i]
        if s.size >= min_n:
            out[i] = np.median(s)
    return out


def interp_curve(cent, curve, lx):
    ok = ~np.isnan(curve)
    return np.interp(lx, cent[ok], curve[ok])


def lab(rgb):
    m = np.array([[0.4124564, 0.3575761, 0.1804375], [0.2126729, 0.7151522, 0.0721750], [0.0193339, 0.1191920, 0.9503041]])
    xyz = np.clip(rgb, 0, 1) @ m.T / np.array([0.95047, 1.0, 1.08883])
    f = np.where(xyz > (6 / 29) ** 3, np.cbrt(xyz), xyz / (3 * (6 / 29) ** 2) + 4 / 29)
    return np.stack([116 * f[..., 1] - 16, 500 * (f[..., 0] - f[..., 1]), 200 * (f[..., 1] - f[..., 2])], -1)


def frame_stats(rgb):
    L = lab(rgb)
    return dict(L_mean=float(L[..., 0].mean()), L_p5=float(np.percentile(L[..., 0], 5)), L_p95=float(np.percentile(L[..., 0], 95)),
                C_mean=float(np.hypot(L[..., 1], L[..., 2]).mean()))


def srgb_decode(v):
    return np.where(v <= 0.04045, v / 12.92, ((v + 0.055) / 1.055) ** 2.4)


def engine_dorf(lin, m):
    """The engine's camera before this task (pass.rs CameraResponse::DorfDigitalMedian)."""
    c = np.clip(lin / m * ISO_METER * 1.4677, 0, 1)
    n, kn = 1.0976, 0.2343 ** 1.0976
    xn = c ** n
    return srgb_decode(xn / (xn + kn) * (1 + kn))


def saturate(rgb, s):
    y = (rgb @ YW)[..., None]
    return np.maximum(y + s * (rgb - y), 0)


def best_s(pred, target_c):
    ss = np.arange(0.6, 2.51, 0.02)
    c = [frame_stats(saturate(pred, s))["C_mean"] for s in ss]
    return float(np.interp(target_c, c, ss)) if np.all(np.diff(c) > 0) else float(ss[np.argmin(np.abs(np.array(c) - target_c))])


def is_test(name):
    return hashlib.sha1(name.encode()).digest()[0] % 2 == 1


def load(label, d, bv_min):
    scenes = []
    for f in sorted(os.listdir(d)):
        if not f.endswith(".npz"):
            continue
        z = np.load(os.path.join(d, f))
        bv = float(z["bv"])
        if float(z["corr"]) < 0.75 or not np.isfinite(bv) or bv < bv_min:
            continue
        lin, out = z["lin"].astype(np.float64), z["out"].astype(np.float64)
        # Raw-clipped pixels carry no scene value; JPEG values are kept whatever they are
        # (excluding white or black JPEG pixels would bias the curve's ends).
        ok = (z["clipped"] < 0.01) & (lin.min(-1) > 0)
        if ok.mean() < 0.3:
            continue
        m = meter(lin @ YW)
        scenes.append(dict(name=f[:-4], label=label, bv=bv, lin=lin, out=out, ok=ok, m=m,
                           camera=str(z["camera"]) if "camera" in z else "HDR+ phone",
                           curve=binned_median(np.log2(np.maximum(lin[ok] / m, 1e-9)).ravel(), out[ok].ravel(), EDGES, CENT),
                           acurve=binned_median(np.log2(np.maximum(lin[ok], 1e-9)).ravel(), out[ok].ravel(), AEDGES, ACENT)))
    return scenes


def fit(scenes, absolute):
    curve = np.nanmedian(np.array([s["curve"] for s in scenes]), 0)
    r = dict(n=len(scenes), log2x=CENT.tolist(), curve=curve.tolist(),
             curve_p25=np.nanpercentile(np.array([s["curve"] for s in scenes]), 25, 0).tolist(),
             curve_p75=np.nanpercentile(np.array([s["curve"] for s in scenes]), 75, 0).tolist())
    if absolute:
        r["log2_sat"] = ACENT.tolist()
        r["acurve"] = np.nanmedian(np.array([s["acurve"] for s in scenes]), 0).tolist()
        pl = np.array([s["m"] for s in scenes])
        r["placement_median"] = float(np.median(pl))
        r["placement_p25"], r["placement_p75"] = float(np.percentile(pl, 25)), float(np.percentile(pl, 75))
    return r


def evaluate(train, test, prof):
    curve = np.array(prof["curve"])
    pred = lambda s: interp_curve(CENT, curve, np.log2(np.maximum(s["lin"] / s["m"], 1e-9)))
    s_fit = float(np.median([best_s(pred(s), frame_stats(s["out"])["C_mean"]) for s in train]))
    rows = []
    for s in test:
        p = pred(s)
        rows.append(dict(name=s["name"], camera=s["camera"], jpeg=frame_stats(s["out"]), engine_dorf=frame_stats(engine_dorf(s["lin"], s["m"])),
                         profile=frame_stats(saturate(p, s_fit))))
    keys = ["L_mean", "L_p5", "L_p95", "C_mean"]
    summ = {m: {k: float(np.median([r[m][k] for r in rows])) for k in keys} for m in ("jpeg", "engine_dorf", "profile")}
    err = {m: {k: float(np.median([abs(r[m][k] - r["jpeg"][k]) for r in rows])) for k in keys} for m in ("engine_dorf", "profile")}
    return dict(saturation=s_fit, n_test=len(rows), median=summ, median_abs_err=err, rows=rows)


def main():
    dst = sys.argv[1]
    bv_min = float(sys.argv[sys.argv.index("--bv-min") + 1]) if "--bv-min" in sys.argv else 7.0
    sets = [a.split("=", 1) for a in sys.argv[2:] if "=" in a]
    res = dict(bv_min=bv_min, sources={
        "hdrplus": "HDR+ burst dataset subset (Hasinoff et al. 2016, gs://hdrplusdata 20171106_subset/results_20161014, CC BY-SA 4.0): merged.dng vs final.jpg, Google phones",
        "cameras": "raw.pixls.us (CC0 and other open licences), one raw per camera model, its embedded camera-rendered JPEG preview"})
    for label, d in sets:
        sc = load(label, d, bv_min)
        train = [s for s in sc if not is_test(s["name"])]
        test = [s for s in sc if is_test(s["name"])]
        prof = fit(train, absolute=(label != "hdrplus"))
        ev = evaluate(train, test, prof)
        res[label] = dict(profile=prof, heldout=ev, n_scenes=len(sc), cameras=sorted({s["camera"] for s in sc}))
        print(f"== {label}: {len(sc)} daylight scenes ({len(train)} train, {len(test)} test), saturation {ev['saturation']:.3f}")
        if "placement_median" in prof:
            print(f"   meter placement (fraction of saturation) median {prof['placement_median']:.4f} p25 {prof['placement_p25']:.4f} p75 {prof['placement_p75']:.4f}")
        for m in ("jpeg", "engine_dorf", "profile"):
            print("  ", m, {k: round(v, 1) for k, v in ev["median"][m].items()}, "abs err" if m != "jpeg" else "",
                  {k: round(v, 1) for k, v in ev["median_abs_err"].get(m, {}).items()})
        c = np.array(prof["curve"])
        print("   meter-relative curve (log2 x: linear display):", " ".join(f"{x:.1f}:{v:.3f}" for x, v in zip(CENT[1::4], c[1::4])))
        if "acurve" in prof:
            a = np.array(prof["acurve"])
            print("   absolute curve (log2 sat: linear display):", " ".join(f"{x:.1f}:{v:.3f}" for x, v in zip(ACENT[1::4], a[1::4])))
    json.dump(res, open(dst, "w"), indent=1)


if __name__ == "__main__":
    main()
