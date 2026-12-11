#!/usr/bin/env python3
"""Write bench/noise.json from named runs (bench-0005, bench-0006).

  python3 bench/tools/make_noise_json.py SPEC.json > bench/noise.json

SPEC.json lists run ids by group: {"date": ..., "full_contended": [...], "full_quiet":
[...], "quick": [...], "aa": [...], "inj": [...], "notes": {...}}. Each group is
summarised with bench/tools/noise.py; the headline metrics are the spread of per-run
GPU p50 / p99 ((max - min) / median, the bench.perf_noise_*_pct definition).
"""
import json
import os
import sys

sys.path.insert(0, os.path.dirname(__file__))
import noise  # noqa: E402

ROOT = os.path.join(os.path.dirname(__file__), "..", "..")


def strip(d):
    return {k: v for k, v in d.items() if k != "rows"}


def main():
    spec = json.load(open(sys.argv[1]))
    sc = os.path.join(ROOT, "out", "scorecards.jsonl")
    cp = os.path.join(ROOT, "out", "compares.jsonl")
    out = {"schema": "stw.noise/1", "date": spec["date"], "machine": "reference (RTX 4070 SUPER, i7-11700)",
           "definition": "spread = (max - min) / median of per-run stress GPU p50 (p99) over runs of unchanged main",
           "targets": {"bench.perf_noise_p50_pct": 2.0, "bench.perf_noise_p99_pct": 5.0}}
    for g in ("full_contended", "full_quiet", "quick"):
        ids = spec.get(g) or []
        if not ids:
            continue
        r = noise.runs(sc, ids)
        mode = "full" if g.startswith("full") else "quick"
        s = strip(r.get(mode, {}))
        s["runs_detail"] = [{k: x[k] for k in ("run_id", "gpu_p50", "gpu_p99", "clock_p50", "temp_max", "load", "invalid")}
                            for x in r.get(mode, {}).get("rows", [])]
        out[g] = s
    for g in ("aa", "inj"):
        ids = spec.get(g) or []
        if ids:
            c = noise.compares(cp, ids)
            out["compare_" + g] = strip(c) | {"runs_detail": c["rows"]}
    out["notes"] = spec.get("notes", {})
    json.dump(out, sys.stdout, indent=1)
    print()


if __name__ == "__main__":
    main()
