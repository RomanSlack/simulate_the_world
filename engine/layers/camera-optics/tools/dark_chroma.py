#!/usr/bin/env python3
"""camera-optics-0012: do camera JPEGs desaturate and darken deep shadows relative to the DoRF
rendering of the same raw? Per scene, for pixels by DoRF L* band: median JPEG C* / DoRF C*
(pixels with DoRF C* > 4) and median JPEG L* - DoRF L*.

    python3 -I dark_chroma.py LABEL=DIR ... [--bv-min 5]
"""
import argparse
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
from hdrplus_fit import load, engine_dorf, lab  # noqa: E402

BANDS = [(2, 8), (8, 15), (15, 25), (25, 40), (40, 70)]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("sets", nargs="+")
    ap.add_argument("--bv-min", type=float, default=5.0)
    a = ap.parse_args()
    for s in a.sets:
        label, d = s.split("=", 1)
        rows = {b: [] for b in BANDS}
        n = 0
        for x in load(label, d, a.bv_min):
            if x["name"].lower().endswith(".dng"):
                continue
            n += 1
            p = lab(engine_dorf(x["lin"], x["m"]))
            j = lab(np.clip(x["out"], 0, 1))
            cp, cj = np.hypot(p[..., 1], p[..., 2]), np.hypot(j[..., 1], j[..., 2])
            for b in BANDS:
                m = x["ok"] & (p[..., 0] >= b[0]) & (p[..., 0] < b[1])
                if m.sum() < 200:
                    continue
                mc = m & (cp > 4)
                cr = float(np.median(cj[mc]) / np.median(cp[mc])) if mc.sum() > 100 else np.nan
                rows[b].append((cr, float(np.median(j[..., 0][m] - p[..., 0][m]))))
        print(f"== {label}: {n} scenes")
        for b, r in rows.items():
            if r:
                r = np.array(r)
                print(f"  DoRF L* {b[0]:2}-{b[1]:2}: n {len(r):3}  JPEG/DoRF C* median {np.nanmedian(r[:, 0]):.2f} (p25 {np.nanpercentile(r[:, 0], 25):.2f}, p75 {np.nanpercentile(r[:, 0], 75):.2f})  dL* median {np.median(r[:, 1]):+.1f} (p25 {np.percentile(r[:, 1], 25):+.1f}, p75 {np.percentile(r[:, 1], 75):+.1f})")


if __name__ == "__main__":
    main()
