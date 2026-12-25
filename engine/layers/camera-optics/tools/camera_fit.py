#!/usr/bin/env python3
"""Fit CAMERA_CURVE and CAMERA_CHROMA from raw files and the cameras' own JPEGs (camera-optics-0016).

    python3 camera_fit.py extract OUT.npz PAIRS_DIR [PAIRS_DIR ...]   (pairs from rpu_pairs.py; numpy only)
    python3 camera_fit.py fit OUT.npz

extract keeps 4,000 pixels per daylight scene (EXIF Bv >= 5, registration >= 0.8) away from edges:
the linear scene over its metered level and the JPEG in linear light. fit drops phones, drones,
small-sensor compacts and board cameras, takes the per-scene median JPEG value at each stop, lines the
scenes up in exposure, takes the population median (one vote per scene), and fits the chroma that remains as a second-order
Fourier series of hue (L1, per-scene medians in 20 degree bins). Half the scenes, split by a hash
of the name, are held out to score it against the DoRF median curve.
"""
import hashlib
import os
import re
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from hdrplus_fit import YW, engine_dorf, lab, meter, srgb_decode  # noqa: E402

SKIP = re.compile(r"iPhone|Pixel|Raspberry|DJI|MI_8|Autel|Kodak|KanDao|Polaroid|FC\d|Xiaomi|COOLPIX|"
                  r"FinePix_(F|HS|S[1-9]\d|SL|E)|DSC-HX|EasyShare|SP550|P880|P712", re.I)
KNOTS = np.arange(-9, 7.0)
LUMA = np.array([0.2126, 0.7152, 0.0722])


def extract(dst, dirs):
    out, names, rng = {}, [], np.random.default_rng(1)
    for d in dirs:
        for f in sorted(x for x in os.listdir(d) if x.endswith(".npz")):
            z = np.load(os.path.join(d, f))
            bv = float(z["bv"])
            if not (float(z["corr"]) >= 0.8 and np.isfinite(bv) and bv >= 5):
                continue
            lin, jpg = z["lin"].astype(float), z["out"].astype(float)
            ok = (z["clipped"] < 0.01) & (lin.min(-1) > 0)
            if ok.mean() < 0.3:
                continue
            ly = np.log(np.maximum(lin @ YW, 1e-6))
            g = np.maximum(np.abs(np.gradient(ly, axis=0)), np.abs(np.gradient(ly, axis=1)))
            k = np.argwhere(ok & (g < np.percentile(g, 60)))
            k = k[rng.choice(len(k), min(4000, len(k)), replace=False)]
            i = len(names)
            names.append(f)
            out[f"l{i}"] = (lin[k[:, 0], k[:, 1]] / meter(lin @ YW)).astype(np.float32)
            out[f"o{i}"] = jpg[k[:, 0], k[:, 1]].astype(np.float32)
    np.savez_compressed(dst, names=np.array(names), **out)
    print(len(names), "scenes")


def encode(x):
    x = np.clip(x, 0, 1)
    return np.where(x <= 0.0031308, 12.92 * x, 1.055 * x ** (1 / 2.4) - 0.055)


def curve_fit(scenes):
    """Median curve after lining the scenes up in exposure. Without that step scenes exposed a stop
    apart blur into one another and the shoulder comes out far too soft (226 instead of 244 of 255
    at 3 stops over the meter). Returns linear values at KNOTS and each scene's shift in stops."""
    grid = np.arange(-9, 6.01, 0.25)
    rows = []
    for lin, jpg in scenes:
        lx, v = np.log2(np.maximum(lin, 1e-9)).ravel(), encode(jpg).ravel()
        near = [v[abs(lx - k) < 0.25] for k in grid]
        rows.append(np.array([np.median(n) if n.size > 60 else np.nan for n in near]))
    ref, steps = np.nanmedian(np.array(rows), 0), np.arange(-3, 3.01, 0.1)
    for _ in range(12):
        have = ~np.isnan(ref)
        shift = np.array([steps[np.argmin([np.nanmean(abs(np.interp(grid + s, grid[have], ref[have]) - c)) for s in steps])] for c in rows])
        shift -= np.median(shift)
        lined = [np.interp(grid - s, grid[~np.isnan(c)], c[~np.isnan(c)], left=np.nan, right=np.nan) for c, s in zip(rows, shift)]
        ref = np.nanmedian(np.array(lined), 0)
    n = (~np.isnan(np.array(lined))).sum(0)
    m = np.array([srgb_decode(ref[np.argmin(abs(grid - k))]) for k in KNOTS])
    ok = np.array([n[np.argmin(abs(grid - k))] >= 20 for k in KNOTS])
    lo, hi = np.argmax(ok), len(ok) - 1 - np.argmax(ok[::-1])
    for i in range(lo - 1, -1, -1):  # toe without scenes: linear
        m[i] = m[i + 1] / 2
    for i in range(hi + 1, len(m)):  # shoulder: the gap to white closes 5x per stop, as over the last measured stop
        m[i] = 1 - (1 - m[i - 1]) / 5 if i < len(m) - 1 else 1.0
    return m, shift


def apply_curve(lin, m):
    return np.exp(np.interp(np.log2(np.maximum(lin, 1e-9)), KNOTS, np.log(m)))


def hue(p):
    a, b = p @ np.array([1, -0.5, -0.5]), (p[..., 1] - p[..., 2]) * 0.8660254
    r = np.maximum(np.hypot(a, b), 1e-6)
    return a / r, b / r, r


def basis(c, s):
    return np.stack([np.ones_like(c), c, s, c * c - s * s, 2 * c * s], -1)


def chroma_fit(scenes, m, shift):
    A, B = [], []
    for (lin, jpg), ev in zip(scenes, shift):
        p, q = encode(apply_curve(lin * 2 ** ev, m)), encode(jpg)
        (c, s, r), (c2, s2, r2), y = hue(p), hue(q), p @ LUMA
        use, h = (r > 0.06) & (y > 0.2) & (y < 0.9), (np.degrees(np.arctan2(s, c)) % 360 // 20).astype(int)
        for b in range(18):
            j = use & (h == b)
            if j.sum() >= 40:
                t = np.radians(b * 20 + 10)
                A.append(basis(np.cos(t), np.sin(t)))
                B.append(np.median(r2[j] * (c[j] * c2[j] + s[j] * s2[j])) / np.median(r[j]))
    A, B = np.array(A), np.array(B)
    x = np.linalg.lstsq(A, B, rcond=None)[0]
    for _ in range(30):
        w = np.maximum(abs(A @ x - B), 0.03) ** -0.5
        x = np.linalg.lstsq(A * w[:, None], B * w, rcond=None)[0]
    return x


def render(lin, m, x):
    p = encode(apply_curve(lin, m))
    c, s, _ = hue(p)
    y = (p @ LUMA)[..., None]
    return np.clip(y + (p - y) * (basis(c, s) @ x)[..., None], 0, 1)


def score(scenes, f):
    """Medians over scenes, each at the exposure (0.1 stop steps) that suits it best."""
    r = []
    for lin, jpg in scenes:
        b = lab(jpg)
        a = min((lab(f(lin * 2 ** ev)) for ev in np.arange(-2, 2.01, 0.1)), key=lambda v: np.median(abs(v - b)[:, 0]))
        ch = [np.median(np.hypot(v[:, 1], v[:, 2])) for v in (a, b)]
        r.append((np.median(np.linalg.norm(a - b, axis=-1)), np.median(np.linalg.norm((a - b)[:, 1:], axis=-1)), ch[0] / ch[1]))
    return dict(zip(("dE", "dE_ab", "chroma_ratio"), np.median(np.array(r), 0).round(2).tolist()))


def fit(src):
    z = np.load(src)
    sc = [(n, (z[f"l{i}"].astype(float), z[f"o{i}"].astype(float))) for i, n in enumerate(z["names"]) if not SKIP.search(str(n))]
    odd = [hashlib.sha1(str(n).encode()).digest()[0] % 2 == 1 for n, _ in sc]
    train, test = [s for (_, s), t in zip(sc, odd) if not t], [s for (_, s), t in zip(sc, odd) if t]
    m, shift = curve_fit(train)
    x = chroma_fit(train, m, shift)
    print(f"{len(train)} train, {len(test)} held out")
    print("dorf         ", score(test, lambda v: engine_dorf(v, 1.0)))
    print("curve, chroma", score(test, lambda v: srgb_decode(render(v, m, x))))
    m, shift = curve_fit([s for _, s in sc])
    print("exposure shift p10, p50, p90, stops", np.percentile(shift, [10, 50, 90]).round(2).tolist())
    print("all scenes: CAMERA_CURVE", m.round(5).tolist(), "\nCAMERA_CHROMA", chroma_fit([s for _, s in sc], m, shift).round(3).tolist())


if __name__ == "__main__":
    fit(sys.argv[2]) if sys.argv[1] == "fit" else extract(sys.argv[2], sys.argv[3:])
