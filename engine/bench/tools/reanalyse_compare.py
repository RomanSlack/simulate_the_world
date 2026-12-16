#!/usr/bin/env python3
"""Re-run `bench compare` statistics offline under alternative rules (bench-0006).

  python3 bench/tools/reanalyse_compare.py RUN_DIR...

For each compare run directory (compare.json + gpu_samples.jsonl) prints the GPU p50
verdict under several pair-validity and threshold rules, so a rule change can be
tested on recorded A/A and injected-regression runs without new GPU time. Same
statistics as compare.rs: effect = exp(median ln(B/A)) - 1 over valid pairs, 95%
percentile bootstrap CI over pairs, exact Wilcoxon signed-rank p; worse/better needs
p < 0.01, CI excluding 0 and |effect| > threshold; same needs the CI inside the
threshold.
"""
import json
import math
import sys

import numpy as np
from scipy.stats import wilcoxon

RULES = {
    # name: (min clock MHz of every sample in each block, max clock p50 gap in a pair, threshold)
    "shipped (p50 clock_ok >= 2500, thr 1%)": (None, None, 0.01),
    "min clock >= 2700, thr 1%": (2700, None, 0.01),
    "min clock >= 2700, gap <= 1%, thr 1%": (2700, 0.01, 0.01),
    "shipped, thr 2%": (None, None, 0.02),
    "min clock >= 2700, thr 2%": (2700, None, 0.02),
    "cycles (gpu ms x mean block clock), thr 1%": ("cycles", None, 0.01),
    "cycles, thr 2%": ("cycles", None, 0.02),
    "cycles, no clock gate, thr 1%": ("cycles-all", None, 0.01),
}


def verdict(ratios, thr, rng):
    lr = np.log(np.array(ratios))
    n = len(lr)
    if n < 8:
        return "invalid", float("nan"), (float("nan"), float("nan")), float("nan")
    eff = math.expm1(np.median(lr))
    boots = np.median(lr[rng.integers(0, n, size=(4000, n))], axis=1)
    lo, hi = np.expm1(np.percentile(boots, [2.5, 97.5]))
    p = wilcoxon(lr, method="exact").pvalue if np.any(lr != 0) else 1.0
    if p < 0.01 and (lo > 0 or hi < 0) and abs(eff) > thr:
        v = "worse" if eff > 0 else "better"
    elif -thr <= lo and hi <= thr:
        v = "same"
    else:
        v = "unknown"
    return v, eff, (lo, hi), p


def main():
    for d in sys.argv[1:]:
        c = json.load(open(f"{d}/compare.json"))
        samples = [json.loads(x) for x in open(f"{d}/gpu_samples.jsonl") if x.strip()]
        out = {"run": c["run_id"], "arms": [a["spec"] for a in c["arms"]]}
        for name, (min_mhz, gap, thr) in RULES.items():
            ratios = []
            for p in c["pairs"]:
                gate_clock = min_mhz != "cycles-all"
                if not all((b.get("clock_ok") or not gate_clock) and b.get("busy", 0) >= 0.8 for b in p):
                    continue
                if p[0].get("intruders"):
                    continue
                ok = True
                clk = []
                for b in p:
                    s = [x for x in samples if b["t"][0] <= x["t"] <= b["t"][1]]
                    clk.append(sum(x["gr_mhz"] for x in s) / len(s) if s else float("nan"))
                    if isinstance(min_mhz, int) and (not s or min(x["gr_mhz"] for x in s) < min_mhz):
                        ok = False
                if gap and abs(p[1]["gr_mhz_p50"] / p[0]["gr_mhz_p50"] - 1) > gap:
                    ok = False
                if ok and min_mhz in ("cycles", "cycles-all"):
                    ratios.append(p[1]["gpu_p50"] * clk[1] / (p[0]["gpu_p50"] * clk[0]))
                elif ok:
                    ratios.append(p[1]["gpu_p50"] / p[0]["gpu_p50"])
            v, e, ci, pv = verdict(ratios, thr, np.random.default_rng(0x57170006))
            out[name] = {"n": len(ratios), "verdict": v, "effect_pct": round(100 * e, 2),
                         "ci_pct": [round(100 * x, 2) for x in ci], "p_wsr": round(pv, 4)}
        print(json.dumps(out))


if __name__ == "__main__":
    main()
