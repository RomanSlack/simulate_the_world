#!/usr/bin/env python3
"""Scene contrast before the camera, engine against real raw files, and what cameras do with it (camera-optics-0018).

    python3 scene_contrast.py raws PAIRS_DIR [PAIRS_DIR ...] [--names FILE]   (pairs from rpu_pairs.py)
    python3 scene_contrast.py meters PAIRS_DIR [PAIRS_DIR ...]
    python3 scene_contrast.py engine SHOT_DIR [SHOT_DIR ...]                  (stw with STW_DUMP_LIGHT=1)

All contrasts are in stops of linear luminance, on pictures averaged down to 512 px on the long side
(the grid of the raw pairs), so both sides lose the same fine detail. `raws` also fits, per scene, the
camera's own JPEG as the median curve C read at a + s * x (x = stops over the metered level) and
regresses s on the scene's contrast: do cameras stretch flat scenes?
"""
import json
import os
import re
import sys

import numpy as np

YW = np.array([0.2126729, 0.7151522, 0.0721750])
SKIP = re.compile(r"iPhone|Pixel|Raspberry|DJI|MI_8|Autel|Kodak|KanDao|Polaroid|FC\d|Xiaomi|COOLPIX|"
                  r"FinePix_(F|HS|S[1-9]\d|SL|E)|DSC-HX|EasyShare|SP550|P880|P712", re.I)
P = [1, 5, 25, 50, 75, 95, 99]
# pass.rs CAMERA_CURVE (median of 92 cameras), linear display value at log2(signal / meter) = -9 .. 6
CURVE = np.array([1e-4, .00019, .00038, .00077, .00154, .00308, .00662, .01809, .0569, .16271, .36418, .64667, .90339, .98068, .99614, 1.])


def encode(x):
    x = np.clip(x, 0, 1)
    return np.where(x <= 0.0031308, 12.92 * x, 1.055 * x ** (1 / 2.4) - 0.055)


def camera_code(stops):
    return 255 * encode(np.exp(np.interp(stops, np.arange(-9, 7.0), np.log(CURVE))))


def meter(y):
    l = np.sort(np.log2(np.maximum(y.ravel(), 1e-9)))
    return l[int(.05 * l.size): int(.95 * l.size)].mean()


def pct(l):
    return np.percentile(l, P).round(2)


def scenes(dirs, names=None):
    for d in dirs:
        for f in sorted(os.listdir(d)):
            if not f.endswith(".npz") or SKIP.search(f) or (names is not None and f not in names):
                continue
            z = np.load(os.path.join(d, f))
            bv = float(z["bv"])
            if float(z["corr"]) >= 0.8 and np.isfinite(bv) and bv >= 5:
                yield f, z["lin"].astype(float) @ YW, z["out"].astype(float) @ YW, z["clipped"] > 0.01


def raws(dirs, names):
    ref, steps_a, steps_s = np.arange(-9, 6.01, .25), np.arange(-2, 2.01, .1), np.arange(.6, 1.61, .05)
    rows = []
    for f, y, o, clip in scenes(dirs, names):
        l = np.log2(np.maximum(y, 1e-7)) - meter(y)
        q, code = pct(l), 255 * encode(o)
        bins = [(b, np.median(code[(abs(l - b) < .125) & ~clip])) for b in ref if ((abs(l - b) < .125) & ~clip).sum() > 60]
        b, c = np.array(bins).T
        err, a, s = min((np.mean(abs(camera_code(a + s * b) - c)), a, s) for a in steps_a for s in steps_s)
        rows.append((q[-1] - q[0], q[-2] - q[1], s, a, err, *np.percentile(code, [1, 50, 99]), *q))
        print(f"{f[:44]:44s} p99/p1 {q[-1]-q[0]:5.2f}  p95/p5 {q[-2]-q[1]:5.2f}  slope {s:.2f} shift {a:+.1f} err {err:4.1f}  JPEG p1 p50 p99 "
              + " ".join(f"{v:4.0f}" for v in np.percentile(code, [1, 50, 99])))
    r = np.array(rows)
    print(len(r), "scenes; p10, p50, p90:")
    for i, n in enumerate(("p99/p1 stops", "p95/p5 stops", "slope", "shift", "fit err, codes", "JPEG p1", "JPEG p50", "JPEG p99")):
        print(f"  {n:16s}", np.percentile(r[:, i], [10, 50, 90]).round(2))
    x, y = r[:, 1], r[:, 2]
    rng, sl = np.random.default_rng(1), []
    for _ in range(2000):
        k = rng.integers(0, len(x), len(x))
        sl.append(np.polyfit(np.log2(x[k]), np.log2(y[k]), 1)[0])
    print("log slope against log contrast (p95/p5): exponent %.2f, 90%% interval %.2f to %.2f, r %.2f" % (
        np.polyfit(np.log2(x), np.log2(y), 1)[0], *np.percentile(sl, [5, 95]), np.corrcoef(np.log2(x), np.log2(y))[0, 1]))


def meters(dirs, names):
    """Which scene measurement says best how bright a camera develops a scene? Shift a (slope 1) of each
    JPEG against candidate meters, all in stops over the plain frame meter; leave-one-out residual."""
    A, X, n = [], [], None
    for f, y, o, clip in scenes(dirs, names):
        ly = np.log2(np.maximum(y, 1e-7))
        l, code = ly - meter(y), 255 * encode(o)
        k = ~clip & (l > -5) & (l < 3)
        e = [np.mean(abs(camera_code(l[k][::7] + a) - code[k][::7])) for a in np.arange(-3, 3.01, .1)]
        h, w = l.shape
        yy, xx = np.mgrid[0:h, 0:w]
        low, ctr = l[h * 2 // 5:], np.exp(-(((yy / h - .5) / .3) ** 2 + ((xx / w - .5) / .3) ** 2))
        lin = np.exp2(l)
        n = {"arith mean": np.log2(lin.mean()), "lower 3/5": low.mean(), "centre": (l * ctr).sum() / ctr.sum(), "p25": np.percentile(l, 25),
             "p50": np.percentile(l, 50), "p90": np.percentile(l, 90), "p98": np.percentile(l, 98),
             "dark half mean": l[l <= np.median(l)].mean(), "upper 2/5": l[:h * 2 // 5].mean()}
        A.append(np.arange(-3, 3.01, .1)[int(np.argmin(e))])
        X.append(list(n.values()))
    A, X = np.array(A), np.array(X)

    def loo(M):
        r = []
        for i in range(len(A)):
            t = np.arange(len(A)) != i
            r.append(A[i] - M[i] @ np.linalg.lstsq(M[t], A[t], rcond=None)[0])
        return np.sqrt(np.mean(np.square(r))), np.median(np.abs(r))
    one = np.ones((len(A), 1))
    print(f"{len(A)} scenes, shift sd {A.std():.2f}; constant alone: rms %.2f, median %.2f stops" % loo(one))
    for i, k in enumerate(n):
        M = np.hstack([one, X[:, i:i + 1]])
        c = np.linalg.lstsq(M, A, rcond=None)[0]
        print(f"  {k:15s} weight {-c[1]:+.2f} offset {c[0]:+.2f}  rms %.2f median %.2f" % loo(M))


def block(a, long_side=512):
    f = max(1, round(max(a.shape[:2]) / long_side))
    h, w = a.shape[0] // f * f, a.shape[1] // f * f
    return a[:h, :w].reshape(h // f, f, w // f, f, *a.shape[2:]).mean((1, 3))


def load(d):
    """Scene radiance (W m^-2 sr^-1 per channel), sky mask, white balance, pre_exposure of one dump."""
    j = json.load(open(os.path.join(d, "shot-00000.view.json")))
    h, w = j["h"], j["w"]
    hdr = np.fromfile(os.path.join(d, "shot-00000.hdr.f16x4"), np.float16).reshape(h, w, 4)[..., :3].astype(np.float32)
    sky = np.fromfile(os.path.join(d, "shot-00000.depth.f32"), np.float32).reshape(h, w) == 0
    log = open(os.path.join(d, "log.txt")).read()
    pre = float(re.findall(r"pre_exposure ([\d.e+-]+)", log)[-1])
    wb = np.array([float(v) for v in re.findall(r"wb \[([^\]]+)\]", log)[-1].split(",")])
    return hdr / pre, sky, wb, pre


def engine(dirs):
    for d in dirs:
        rad, sky, _, _ = load(d)
        y, s = block(rad @ YW.astype(np.float32)), block(sky.astype(np.float32))
        l, land = np.log2(np.maximum(y, 1e-7)), s < .01
        m = meter(y)
        print(f"{d}: meter {683 * 2 ** m:.0f} cd/m2, sky share {s.mean():.2f}")
        for n, k in (("frame", np.ones_like(land)), ("land", land), ("sky", s > .99)):
            if k.mean() > .02:
                q = pct(l[k] - m)
                print(f"  {n:6s} stops over meter p1..p99 {q}  p99/p1 {q[-1]-q[0]:.2f} p95/p5 {q[-2]-q[1]:.2f}  median curve codes p1 p50 p99 "
                      + " ".join(f"{v:.0f}" for v in camera_code(q[[0, 3, 6]])))


if __name__ == "__main__":
    a = sys.argv[2:]
    names = None
    if "--names" in a:
        i = a.index("--names")
        names = set(open(a[i + 1]).read().split())
        del a[i:i + 2]
    {"raws": lambda: raws(a, names), "meters": lambda: meters(a, names), "engine": lambda: engine(a)}[sys.argv[1]]()
