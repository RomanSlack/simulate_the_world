#!/bin/bash
# clouds-0015: GPU time of the `clouds` group at a --stand view (exclusive lock, clocks logged).
#   STW=binary [EYE=9000] [UTC=2012-06-26T02:15] [WARM=300] timing.sh OUT_DIR LAT,LON,HEADING,PITCH FOV
set -euo pipefail
OUT=$1; STAND=$2; FOV=$3
mkdir -p "$OUT"
nvidia-smi --query-gpu=clocks.gr,pstate,utilization.gpu --format=csv,noheader,nounits -lms 100 > "$OUT/clocks.csv" &
SMI=$!
tools/gpu-lock timeout -k 10 280 "$STW" --headless --stand "$STAND" --eye "${EYE:-9000}" --fov "$FOV" --utc "${UTC:-2012-06-26T02:15}" \
  --clouds --clouds-snapshot "${SNAP:-era5-2012-06-25T21-blcu}" --no-hud --size 1920x1080 \
  --shots 40 --warm "${WARM:-300}" --shots-dir "$OUT" --stats "$OUT/stats.jsonl" > "$OUT/log.txt" 2>&1 || true
kill $SMI
rm -rf "$OUT"/shot-* 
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
for k in ("clouds", "_frame_gpu_total"):
    v = g.get(k, [])
    v = v[48:] if len(v) > 96 else v
    if v:
        print(f"{d.split('/')[-1]:18s} {k:18s} n {len(v):4d} p50 {q(v, .5):7.3f} p99 {q(v, .99):7.3f} ms")
c = [int(l.split(",")[0]) for l in open(d + "/clocks.csv") if l.strip()]
print("clocks MHz min/median/max", min(c), sorted(c)[len(c) // 2], max(c))
PY
