#!/usr/bin/env python3
"""One-line-per-block summary of a bench run directory (loop period vs GPU time).

Usage: python3 bench/tools/run_summary.py out/<run_id> [label]
Loop period = time between consecutive submits. If it exceeds the GPU frame time
(gpu_total_ms, ballast included), the loop is CPU-bound and the GPU idles.
"""
import json
import sys


def p(v, q):
    v = sorted(v)
    return v[min(len(v) - 1, max(0, int(-(-q * len(v) // 1)) - 1))] if v else float("nan")


d = sys.argv[1]
label = sys.argv[2] if len(sys.argv) > 2 else ""
c = json.load(open(d + "/scorecard.json"))
fr = [json.loads(line) for line in open(d + "/frames.jsonl")]
for blk in sorted({f["block"] for f in fr}):
    F = sorted((f for f in fr if f["block"] == blk), key=lambda f: f["t_submit_s"])
    per = [(b["t_submit_s"] - a["t_submit_s"]) * 1e3 for a, b in zip(F, F[1:])]
    g = [f["gpu_total_ms"] for f in F]
    cpu = [f["cpu_ms"] for f in F]
    print(f"{label} {blk}: period p50 {p(per, .5):.2f} p99 {p(per, .99):.2f} max {max(per):.1f} | "
          f"gpu_total p50 {p(g, .5):.2f} | cpu p50 {p(cpu, .5):.2f} p99 {p(cpu, .99):.2f}")
for name, pp in (c.get("perf") or {}).get("paths", {}).items():
    print(f"  {name}: busy {pp['gpu_busy_frac']} clock {pp['clock']['gr_clock_mhz']} util {pp['clock']['util_pct_p50']} "
          f"gpu p50/p99 {pp['gpu_ms']['p50']}/{pp['gpu_ms']['p99']}")
print(f"  invalid {c['invalid_reasons']} load {c['conditions']['loadavg_1m']} wall {c['bench'].get('wall_s')}")
