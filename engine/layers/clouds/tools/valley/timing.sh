#!/bin/bash
# clouds-0012: GPU time of the `clouds` group at the Valley View standpoint (exclusive lock,
# nvidia-smi clocks logged). Holds the main view (frame 50) and the +30 deg view (150) for
# WARM frames each, then prints the per-group p50 / p99 from the app's stats.
#   [STW_CLOUDS_SETTINGS=...] layers/clouds/tools/valley/timing.sh OUT_DIR
set -euo pipefail
OUT=$1
T=${CARGO_TARGET_DIR:-target}/release/stw
mkdir -p "$OUT"; rm -f "$OUT/stats.jsonl"
nvidia-smi --query-gpu=clocks.gr,pstate,utilization.gpu --format=csv,noheader,nounits -lms 100 > "$OUT/clocks.csv" &
SMI=$!
trap 'kill $SMI 2>/dev/null' EXIT
tools/gpu-lock "$T" --headless --path layers/clouds/tools/valley/valley-view-stills.path.toml \
  --utc 2012-06-25T21:00 --clouds --clouds-snapshot ${SNAP:-era5-2012-06-25T21} ${PROFILE---clouds-profile valley-view --aod 0.05 --response dorf --no-vignetting --wb scene} --no-hud \
  --shots 50,150 --warm "${WARM:-400}" --shots-dir "$OUT" --stats "$OUT/stats.jsonl" > "$OUT/log.txt" 2>&1 || { tail -3 "$OUT/log.txt"; exit 1; }
kill $SMI; trap - EXIT
python3 -I - "$OUT" <<'PY'
import json, sys
d = sys.argv[1]
g = {}
for line in open(d + "/stats.jsonl"):
    r = json.loads(line)
    if r.get("type") != "gpu":
        continue
    for k, v in r["passes"].items():
        g.setdefault(k, []).append(v)
    g.setdefault("_frame_gpu_total", []).append(r["gpu_ms_total"])
def q(v, p):
    v = sorted(v); return v[min(len(v) - 1, int(p * len(v)))]
for k, v in sorted(g.items()):
    v = v[48:] if len(v) > 96 else v
    print(f"{k:24s} n {len(v):5d} p50 {q(v, .5):7.3f} p99 {q(v, .99):7.3f} ms")
c = [int(l.split(",")[0]) for l in open(d + "/clocks.csv") if l.strip()]
print("clocks MHz min/median/max", min(c), sorted(c)[len(c) // 2], max(c))
PY
