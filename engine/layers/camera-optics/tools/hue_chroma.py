#!/usr/bin/env python3
"""camera-optics-0010: does a camera's JPEG boost chroma by hue (blue sky, foliage) relative
to the engine's DoRF rendering of the same linear scene? Held-out and training scenes of the
camera-optics-0003 pair sets (RAW develop vs the device's own JPEG), daylight only.

    python3 -I hue_chroma.py LABEL=DIR ... [--bv-min 5]
Per set: median over scenes of the ratio JPEG C* / DoRF C* in hue bins (Lab of DoRF), for
pixels with DoRF C* > 8 and 25 < L* < 90, plus the median L* and hue shift.
"""
import argparse
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
from hdrplus_fit import load, engine_dorf, lab  # noqa: E402

BINS = {"red-orange 0-60": (0, 60), "yellow 60-100": (60, 100), "green 100-170": (100, 170),
        "cyan 170-230": (170, 230), "blue sky 230-290": (230, 290), "purple 290-360": (290, 360)}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("sets", nargs="+")
    ap.add_argument("--bv-min", type=float, default=5.0)
    a = ap.parse_args()
    for s in a.sets:
        label, d = s.split("=", 1)
        sc = load(label, d, a.bv_min)
        rows = {k: [] for k in BINS}
        for x in sc:
            p = lab(engine_dorf(x["lin"], x["m"]))
            j = lab(np.clip(x["out"], 0, 1))
            cp, cj = np.hypot(p[..., 1], p[..., 2]), np.hypot(j[..., 1], j[..., 2])
            h = np.degrees(np.arctan2(p[..., 2], p[..., 1])) % 360
            hj = np.degrees(np.arctan2(j[..., 2], j[..., 1])) % 360
            ok = x["ok"] & (cp > 8) & (p[..., 0] > 25) & (p[..., 0] < 90)
            for k, (h0, h1) in BINS.items():
                m = ok & (h >= h0) & (h < h1)
                if m.sum() < 200:
                    continue
                dh = (hj[m] - h[m] + 180) % 360 - 180
                rows[k].append((np.median(cj[m]) / np.median(cp[m]), np.median(j[..., 0][m] - p[..., 0][m]), np.median(dh)))
        print(f"== {label}: {len(sc)} scenes")
        for k, r in rows.items():
            if not r:
                continue
            r = np.array(r)
            print(f"  {k:18} n {len(r):3}  C ratio median {np.median(r[:, 0]):.2f} (p25 {np.percentile(r[:, 0], 25):.2f}, p75 {np.percentile(r[:, 0], 75):.2f})  dL {np.median(r[:, 1]):+.1f}  dhue {np.median(r[:, 2]):+.1f}")


if __name__ == "__main__":
    main()
