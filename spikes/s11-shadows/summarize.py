#!/usr/bin/env python3
"""Print S11 result tables (markdown) from summary-*.json and accuracy.jsonl.

Usage: python3 summarize.py <timing dir> [accuracy dir]
"""
import json
import sys
from pathlib import Path

timing = Path(sys.argv[1])
SEGS = ["landing", "grass-sun", "grass-away", "stress"]
ARMS = ["a", "a1", "a-scroll", "b-nograss", "b-half", "b-rest", "b"]

print("| arm | segment | GPU sun p50 / p99 (ms) | parts p99 (ms) | CPU sun p50 / p99 (ms) | trees | AS MB (resident) |")
print("|---|---|---|---|---|---|---|")
for arm in ARMS:
    f = timing / f"summary-{arm}.json"
    if not f.exists():
        continue
    s = json.loads(f.read_text())
    for seg in SEGS:
        v = s["segments"].get(seg)
        if not v:
            continue
        keys = ["a_cull", "a_c0", "a_c1", "a_eval"] if arm.startswith("a") else ["b_blas", "b_tlas", "b_trace", "b_filter"]
        parts = ", ".join(f"{k[2:]} {v[k]['p99']:.2f}" for k in keys)
        g, c = v["gpu_sun_total"], v["cpu_sun"]
        asmb = v["as_bytes_resident_mb"]["p99"] if not arm.startswith("a") else 0
        print(f"| {arm} | {seg} | {g['p50']:.2f} / {g['p99']:.2f} | {parts} | {c['p50']:.2f} / {c['p99']:.2f} | {v['trees']['p50']:.0f} | {asmb:.0f} |")
for arm in ARMS:
    f = timing / f"summary-{arm}.json"
    if f.exists():
        s = json.loads(f.read_text())
        print(f"- {arm}: clock {s['clock']}, process VRAM peak {s['vram_process_peak_mib']} MiB, wgpu errors {s['wgpu_errors']}, load {s.get('loadavg_end')}")

if len(sys.argv) > 2:
    acc = Path(sys.argv[2]) / "accuracy.jsonl"
    rows = [json.loads(l) for l in acc.read_text().splitlines()]
    # Optional third arg: an accuracy dir run with --arm a1; merge its "a1" column by frame.
    if len(sys.argv) > 3:
        a1 = {json.loads(l)["frame"]: json.loads(l)["a1"] for l in (Path(sys.argv[3]) / "accuracy.jsonl").read_text().splitlines()}
        for r in rows:
            if r["frame"] in a1:
                r["a1"] = a1[r["frame"]]
        rows = [r for r in rows if "a1" in r]
    names = [n for n in ["a", "a1", "b", "b-half", "b-rest", "b-nograss"] if n in rows[0]]
    print()
    print("| frame | segment | AGL m | GT shadowed / penumbra / mean V | " + " | ".join(f"{n} err px (pen / out) / 4x4" for n in names) + " |")
    print("|---|---|---|---|" + "---|" * len(names))
    for r in rows:
        cells = [f"{r[n]['sun_vis_err']:.3f} ({r[n]['err_in_penumbra']:.2f} / {r[n]['err_outside_penumbra']:.3f}) / {r[n].get('sun_vis_err_4x4', float('nan')):.3f}" for n in names]
        print(f"| {r['frame']} | {r['segment']} | {r['agl']:.1f} | {r['shadow_frac']:.2f} / {r['pen_frac']:.3f} / {r.get('mean_v_gt', float('nan')):.2f} | " + " | ".join(cells) + " |")
    print()
    print("flicker (mean abs frame-to-frame change minus the reference's):",
          {r["frame"]: {n: round(r[n]["flicker"], 4) for n in names if "flicker" in r[n]} for r in rows if "flicker" in r[names[0]]})
