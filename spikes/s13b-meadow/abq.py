#!/usr/bin/env python3
"""Compact per-band p99 table of bench tags (full-clock frames only, via analyze.bench).
Usage: python3 abq.py tag...   (rewrites summary-bench.json and chart-bench.png for these tags)"""
import contextlib, io, json, os, sys

import analyze

tags = sys.argv[1:]
with contextlib.redirect_stdout(io.StringIO()):
    analyze.bench(tags)
d = json.load(open(os.path.join(analyze.OUT, "summary-bench.json")))
short = {"10 km-2 km": "10k-2k", "2 km-300 m": "2k-300", "300-50 m": "300-50", "50-5 m": "50-5", "5-0.5 m": "5-0.5", "0.5-0.1 m": "0.5-0.1"}
print("p99 total ms per band [gen, shadow, main, comp p99]; full-clock frames / frames")
print(f"{'tag':10s} {'ok':>9s} " + " ".join(f"{v:>25s}" for v in short.values()))
for t in tags:
    r = d[t]
    cells = []
    for b in short:
        v = r["bands"].get(b)
        cells.append(f"{v['p99']:5.2f} [{v['gen_p99']:.2f} {v['shadow_p99']:.2f} {v['main_p99']:.2f} {v['comp_p99']:.2f}]" if v else "-")
    print(f"{t:10s} {r['full_clock']:4d}/{r['frames']:4d} " + " ".join(f"{c:>25s}" for c in cells))
