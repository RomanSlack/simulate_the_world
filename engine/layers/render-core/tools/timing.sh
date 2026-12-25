#!/bin/bash
# render-core-0013 (from clouds/tools/above/timing.sh): GPU time per pass group at a --stand view
# (exclusive lock, clocks logged).
#   STW=binary [EYE=9000] [UTC=2012-06-26T02:15] [WARM=300] timing.sh OUT_DIR LAT,LON,HEADING,PITCH FOV [extra stw args]
# Keeps the final still as OUT_DIR/still.png (lossless, for image diffs) and prints every
# pass with --per-pass.
set -euo pipefail
OUT=$1; STAND=$2; FOV=$3; shift 3
mkdir -p "$OUT"; rm -f "$OUT/stats.jsonl"
nvidia-smi --query-gpu=clocks.gr,pstate,utilization.gpu --format=csv,noheader,nounits -lms 100 > "$OUT/clocks.csv" &
SMI=$!
trap 'kill $SMI 2>/dev/null' EXIT
# NOCLOUDS=1: the same view without --clouds (frame total only).
CLOUDARGS="--clouds --clouds-snapshot ${SNAP:-era5-2012-06-25T21-blcu}"
[ -n "${NOCLOUDS:-}" ] && CLOUDARGS=""
tools/gpu-lock timeout -k 10 280 "$STW" --headless --stand "$STAND" --eye "${EYE:-9000}" --fov "$FOV" --utc "${UTC:-2012-06-26T02:15}" \
  $CLOUDARGS --no-hud --size "${SIZE:-1920x1080}" \
  --shots 40 --warm "${WARM:-300}" --shots-dir "$OUT" --stats "$OUT/stats.jsonl" "$@" > "$OUT/log.txt" 2>&1 || { tail -3 "$OUT/log.txt"; exit 1; }
kill $SMI; trap - EXIT
for f in "$OUT"/shot-*.ppm; do python3 -I -c "
import sys
from PIL import Image
Image.open(sys.argv[1]).save(sys.argv[2])" "$f" "$OUT/still.png" && rm -f "$f"; done
python3 -I - "$OUT" <<'PY'
import json, os, sys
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
for k in sorted(g):
    if not (k.startswith(os.environ.get("PASSES", "")) or k == "_frame_gpu_total"):
        continue
    v = g.get(k, [])
    v = v[48:] if len(v) > 96 else v
    if v:
        print(f"{d.split('/')[-1]:18s} {k:18s} n {len(v):4d} p50 {q(v, .5):7.3f} p99 {q(v, .99):7.3f} ms")
c = [int(l.split(",")[0]) for l in open(d + "/clocks.csv") if l.strip()]
print("clocks MHz min/median/max", min(c), sorted(c)[len(c) // 2], max(c))
PY
