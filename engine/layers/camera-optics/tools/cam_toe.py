#!/usr/bin/env python3
"""camera-optics-0012: what scene ratio could a real camera have turned into a given pair of
JPEG values? For every daylight raw+JPEG scene (camera-optics-0003 sets), invert that scene's
own measured curve (JPEG-linear vs log2 signal/meter, hdrplus_fit.load) at two JPEG values
and report the implied signal ratio. Shows how much a camera's toe can deepen shadows
relative to the DoRF median used to linearise photos.

    python3 -I cam_toe.py --dark 0.00426 --ref 0.25818 cameras=DIR ...
"""
import argparse
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
from hdrplus_fit import load, CENT  # noqa: E402


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--dark", type=float, required=True)
    ap.add_argument("--ref", type=float, required=True)
    ap.add_argument("--bv-min", type=float, default=5.0)
    ap.add_argument("--all", action="store_true", help="list every scene")
    ap.add_argument("sets", nargs="+")
    a = ap.parse_args()
    for s in a.sets:
        label, d = s.split("=", 1)
        r = []
        for x in load(label, d, a.bv_min):
            if x["name"].lower().endswith(".dng"):  # converted DNG previews are the converter's rendering
                continue
            c = np.array(x["curve"], dtype=float)
            ok = np.isfinite(c)
            if ok.sum() < 8:
                continue
            cc = np.maximum.accumulate(np.where(ok, c, 0.0))
            lo, hi = cc[ok].min(), cc[ok].max()
            if not (lo < a.dark < hi and lo < a.ref < hi):
                continue
            xd = np.interp(a.dark, cc[ok], CENT[ok])
            xr = np.interp(a.ref, cc[ok], CENT[ok])
            r.append((2.0 ** (xd - xr), x["camera"]))
        v = np.array([q[0] for q in r])
        print(f"== {label}: {len(v)} scenes; implied dark/ref ratio p5 {np.percentile(v, 5):.4f} p25 {np.percentile(v, 25):.4f} "
              f"median {np.median(v):.4f} p75 {np.percentile(v, 75):.4f} p95 {np.percentile(v, 95):.4f} max {v.max():.4f}")
        for q in sorted(r, reverse=True)[:5]:
            print(f"   {q[0]:.4f} {q[1]}")
        if a.all:
            for q in sorted(r, key=lambda q: q[1]):
                print(f"   {q[0]:.4f} {q[1]}")


if __name__ == "__main__":
    main()
