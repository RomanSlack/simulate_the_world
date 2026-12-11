#!/usr/bin/env python3
"""Noise-floor analysis for the bench (bench-0005, bench-0006).

  python3 bench/tools/noise.py runs out/scorecards.jsonl RUN_ID_PREFIX...
      per-run stress GPU p50/p99 of the named quick/full runs, their spread
      ((max - min) / median, the bench.perf_noise_*_pct definition), robust SD, and
      what each run saw (clock p50, temperature, load, desktop clients) plus the
      within-run clock/time correlation (frames.jsonl against gpu_samples.jsonl).
  python3 bench/tools/noise.py compares out/compares.jsonl RUN_ID_PREFIX...
      verdict counts, effect sizes and CI widths of the named `bench compare` runs, and
      the per-block clock against per-block GPU median (is clock the noise source?).

Prints JSON on stdout (pipe into bench/noise.json pieces by hand; see bench/README.md).
"""
import json
import statistics
import sys


def load_lines(p):
    return [json.loads(line) for line in open(p) if line.strip()]


def spread_pct(v):
    return 100.0 * (max(v) - min(v)) / statistics.median(v)


def robust_sd_pct(v):
    m = statistics.median(v)
    return 100.0 * 1.4826 * statistics.median([abs(x - m) for x in v]) / m


def pearson(x, y):
    if len(x) < 3:
        return float("nan")
    mx, my = statistics.fmean(x), statistics.fmean(y)
    sxy = sum((a - mx) * (b - my) for a, b in zip(x, y))
    sxx = sum((a - mx) ** 2 for a in x)
    syy = sum((b - my) ** 2 for b in y)
    return sxy / (sxx * syy) ** 0.5 if sxx > 0 and syy > 0 else float("nan")


def runs(path, prefixes):
    cards = [c for c in load_lines(path) if any(c["run_id"].startswith(p) or p in c["run_id"] for p in prefixes)]
    out = {}
    for mode in ("quick", "full"):
        cs = [c for c in cards if c["bench"]["mode"] == mode and c.get("perf")]
        if not cs:
            continue
        rows = []
        for c in cs:
            s = c["perf"]["paths"]["stress-1000mph-100m"]
            seg = s["segments"].get("stress", s)
            cond = c["conditions"]
            rows.append({
                "run_id": c["run_id"],
                "gpu_p50": seg["gpu_ms"]["p50"], "gpu_p99": seg["gpu_ms"]["p99"],
                "path_gpu_p50": s["gpu_ms"]["p50"], "path_gpu_p99": s["gpu_ms"]["p99"],
                "clock_p50": (s.get("clock") or {}).get("gr_clock_mhz", {}).get("p50"),
                "temp_max": (s.get("clock") or {}).get("temp_c_max"),
                "busy": s.get("gpu_busy_frac"),
                "load": [cond["loadavg_1m"]["start"], cond["loadavg_1m"]["end"]],
                "invalid": c["invalid_reasons"],
                "desktop_clients": len(cond["desktop"]["gpu_clients"]),
            })
        valid = [r for r in rows if not r["invalid"]]
        # "Clean" ignores only other_gpu_compute (unlocked GPU users elsewhere on the machine).
        clean = [r for r in rows if not [x for x in r["invalid"] if x != "other_gpu_compute"]]
        summ = {"runs": len(rows), "valid": len(valid), "clean": len(clean), "rows": rows}
        for label, sel in (("all", rows), ("clean", clean), ("valid", valid)):
            for k in ("gpu_p50", "gpu_p99"):
                v = [r[k] for r in sel]
                if len(v) >= 2:
                    summ[f"{label}_{k}"] = {"n": len(v), "spread_pct": round(spread_pct(v), 2), "robust_sd_pct": round(robust_sd_pct(v), 2),
                                            "median": statistics.median(v), "min": min(v), "max": max(v)}
        clk = [(r["clock_p50"], r["gpu_p50"]) for r in rows if r["clock_p50"]]
        summ["corr_clock_vs_gpu_p50"] = round(pearson([a for a, _ in clk], [b for _, b in clk]), 3)
        # Clock-normalised p50 (gpu_ms x clock / 2,790 MHz): does scaling by clock remove the spread?
        norm = [r["gpu_p50"] * r["clock_p50"] / 2790.0 for r in rows if r["clock_p50"]]
        if len(norm) >= 2:
            summ["all_gpu_p50_clock_normalised_spread_pct"] = round(spread_pct(norm), 2)
        out[mode] = summ
    return out


def compares(path, prefixes):
    cs = [c for c in load_lines(path) if any(c["run_id"].startswith(p) or p in c["run_id"] for p in prefixes)]
    out = {"runs": len(cs), "verdicts": {}, "rows": []}
    blk_clock, blk_gpu = [], []
    for c in cs:
        m = c["metrics"]["gpu_ms p50"]
        out["verdicts"][c["verdict"]] = out["verdicts"].get(c["verdict"], 0) + 1
        if m["effect"] is None:  # no valid pairs: counted as a verdict, no effect to report
            out.setdefault("no_valid_pairs", 0)
            out["no_valid_pairs"] += 1
            continue
        # Alternative rule for the record: Mann-Whitney U on block medians (spec text).
        mwu_worse = m["p_mwu"] is not None and m["p_mwu"] < 0.01 and m["effect"] > m["threshold"]
        out["rows"].append({
            "run_id": c["run_id"], "arms": [a["spec"] for a in c["arms"]], "verdict": c["verdict"],
            "effect_pct": round(100 * m["effect"], 3), "ci_pct": [round(100 * x, 3) for x in m["ci95"]],
            "p_mwu": m["p_mwu"], "p_wsr": m["p_wsr"], "sd_log_pct": round(100 * m["sd_log"], 3),
            "mde_pct": None if m["mde"] is None else round(100 * m["mde"], 3), "mwu_rule_worse": mwu_worse,
            "p99_verdict": c["metrics"]["gpu_ms p99"]["verdict"], "p99_effect_pct": round(100 * c["metrics"]["gpu_ms p99"]["effect"], 3),
            "valid_pairs": c["conditions"]["valid_pairs"], "load": c["conditions"]["loadavg_1m"],
            "desktop_idle_s": c["conditions"]["desktop"]["idle_s"], "invalid": c["invalid_reasons"], "wall_s": c["wall_s"],
        })
        # Within each arm, per-block GPU median relative to the arm's median, against the
        # block's clock relative to the run's median clock.
        for i in (0, 1):
            g = [p[i]["gpu_p50"] for p in c["pairs"]]
            k = [p[i]["gr_mhz_p50"] for p in c["pairs"]]
            if None in k:
                continue
            mg, mk = statistics.median(g), statistics.median(k)
            blk_gpu += [x / mg - 1 for x in g]
            blk_clock += [x / mk - 1 for x in k]
    eff = [r["effect_pct"] for r in out["rows"]]
    if len(eff) >= 2:
        out["effect_pct"] = {"median": statistics.median(eff), "sd": round(statistics.stdev(eff), 3), "min": min(eff), "max": max(eff)}
        out["ci_width_pct_median"] = statistics.median([r["ci_pct"][1] - r["ci_pct"][0] for r in out["rows"]])
        out["sd_log_pct_median"] = statistics.median([r["sd_log_pct"] for r in out["rows"]])
        out["mde_pct_median"] = statistics.median([r["mde_pct"] for r in out["rows"] if r["mde_pct"] is not None] or [float("nan")])
    out["mwu_rule_worse"] = sum(r["mwu_rule_worse"] for r in out["rows"])
    out["block_corr_clock_vs_gpu"] = round(pearson(blk_clock, blk_gpu), 3)
    out["block_gpu_robust_sd_pct"] = round(100 * 1.4826 * statistics.median([abs(x) for x in blk_gpu]), 3) if blk_gpu else None
    return out


def main():
    if len(sys.argv) < 4 or sys.argv[1] not in ("runs", "compares"):
        print(__doc__)
        sys.exit(2)
    f = runs if sys.argv[1] == "runs" else compares
    print(json.dumps(f(sys.argv[2], sys.argv[3:]), indent=1))


if __name__ == "__main__":
    main()
