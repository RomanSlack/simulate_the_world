#!/bin/bash
# Owner-view GPU timing of the grass group (grass-0004), exclusive gpu-lock, nvidia-smi SM
# clock sampled every 100 ms during the run. Usage: herb_timing.sh LABEL [BIN]
# Prints p50/p99 of grass and the frame GPU total over frames 200-600, and the share of
# clock samples at >= 90 % of the max SM clock.
set -euo pipefail
LABEL=$1; BIN=${2:-${CARGO_TARGET_DIR:-target}/release/stw}
d=$(mktemp -d)
nvidia-smi --query-gpu=clocks.sm,clocks.max.sm --format=csv,noheader,nounits -lms 100 > "$d/clk.csv" &
smi=$!
tools/gpu-lock timeout -k 10 600 "$BIN" --stand 40.701214,-111.858794,156,2 --utc ${UTC:-2012-06-25T21:00} \
  --clouds --trees --grass --materials analytic --headless --no-hud --shots 0 --warm 600 --shots-dir "$d" --stats "$d/s.jsonl" > "$d/log.txt" 2>&1 || tail -5 "$d/log.txt"
kill $smi || true
python3 - "$d" "$LABEL" <<'PY'
import json, sys, numpy as np
d, label = sys.argv[1:]
g, t = [], []
for l in open(f"{d}/s.jsonl"):
    r = json.loads(l)
    if r.get("type") == "gpu" and r.get("graph_frame", 0) >= 200:
        g.append(r["passes"].get("grass", 0.0)); t.append(r["gpu_ms_total"])
c = np.loadtxt(f"{d}/clk.csv", delimiter=",", ndmin=2)
hi = float((c[:, 0] >= 0.9 * c[:, 1]).mean()) if len(c) else float("nan")
print(json.dumps({"label": label, "frames": len(g), "grass_p50": round(float(np.median(g)), 3), "grass_p99": round(float(np.percentile(g, 99)), 3),
                  "gpu_total_p50": round(float(np.median(t)), 3), "gpu_total_p99": round(float(np.percentile(t, 99)), 3), "sm_clock_hi_share": round(hi, 2)}))
PY
rm -rf "$d"
