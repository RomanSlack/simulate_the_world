#!/usr/bin/env python3
"""How far real cameras follow the frame when they expose (camera-optics-0017). Evaluation only.

    exposure_follow.py extract OUT.json PAIRS_DIR [PAIRS_DIR ...]   (pairs from rpu_pairs.py; numpy only)
    exposure_follow.py fit OUT.json

For each daylight scene of camera_fit.py's set: the frame's own meter reading in EV100 (from the raw,
its EXIF exposure and the sensor's saturation), and how bright the camera's own JPEG shows the scene
against CAMERA_CURVE's median, in stops. Their difference is the reading the picture was developed at.
"""
import json
import os
import re
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from camera_fit import SKIP, curve_fit  # noqa: E402
from hdrplus_fit import ISO_METER, YW, meter  # noqa: E402


def extract(dst, dirs):
    rows, scenes, rng = [], [], np.random.default_rng(1)
    for d in dirs:
        for f in sorted(x for x in os.listdir(d) if x.endswith(".npz")):
            if SKIP.search(f):
                continue
            z = np.load(os.path.join(d, f))
            bv = float(z["bv"])
            if not (float(z["corr"]) >= 0.8 and np.isfinite(bv) and bv >= 5):
                continue
            lin, jpg = z["lin"].astype(float), z["out"].astype(float)
            ok = (z["clipped"] < 0.01) & (lin.min(-1) > 0)
            if ok.mean() < 0.3:
                continue
            y = lin @ YW
            m = meter(y)
            ly = np.log(np.maximum(y, 1e-6))
            g = np.maximum(np.abs(np.gradient(ly, axis=0)), np.abs(np.gradient(ly, axis=1)))
            k = np.argwhere(ok & (g < np.percentile(g, 60)))
            k = k[rng.choice(len(k), min(4000, len(k)), replace=False)]
            scenes.append((lin[k[:, 0], k[:, 1]] / m, jpg[k[:, 0], k[:, 1]]))
            rows.append(dict(name=f, ev=bv + 5, frame_ev=bv + 5 + float(np.log2(m / ISO_METER)),
                             clipped=float((z["clipped"] > 0.5).mean()), jpeg_L=float(np.median(jpg @ YW))))
    _, shift = curve_fit(scenes)
    for r, s in zip(rows, shift):
        r["shift"] = float(s)
    json.dump(rows, open(dst, "w"), indent=0)
    print(len(rows), "scenes")


def fit(src):
    rows = json.load(open(src))
    f, s = np.array([r["frame_ev"] for r in rows]), np.array([r["shift"] for r in rows])
    used = f - s
    print("frame EV p10 p50 p90", np.percentile(f, [10, 50, 90]).round(2), " developed at", np.percentile(used, [10, 50, 90]).round(2))
    for lo, hi in ((0, 30), (13, 30), (14, 30), (0, 13)):
        m = (f >= lo) & (f < hi)
        if m.sum() < 8:
            continue
        # Theil-Sen slope of the developed reading on the frame's reading, bootstrap interval.
        def ts(i):
            a, b = np.meshgrid(i, i)
            k = a < b
            d = f[a[k]] - f[b[k]]
            q = abs(d) > 0.2
            return np.median((used[a[k]] - used[b[k]])[q] / d[q])
        i, rng = np.flatnonzero(m), np.random.default_rng(0)
        b = [ts(np.unique(rng.choice(i, len(i)))) for _ in range(300)]
        print(f"frame EV {lo} to {hi}: {m.sum()} scenes, follow {ts(i):.2f} [{np.percentile(b, 5):.2f}, {np.percentile(b, 95):.2f}], "
              f"brightness over the median {np.median(s[m]):+.2f} stop")
    for lo in np.arange(9, 17):
        m = (f >= lo) & (f < lo + 1)
        if m.any():
            print(f"  EV {lo}-{lo + 1}: n {m.sum():3d}  brightness {np.median(s[m]):+.2f}  p25 {np.percentile(s[m], 25):+.2f} p75 {np.percentile(s[m], 75):+.2f}")


if __name__ == "__main__":
    fit(sys.argv[2]) if sys.argv[1] == "fit" else extract(sys.argv[2], sys.argv[3:])
