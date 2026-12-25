#!/bin/bash
# Same-pose stills from two builds for image differences (perf lane). Runs on the pod, shared lock.
# bench/swarm_ab.sh OUT_DIR BIN_A BIN_B ["POSES"]: writes OUT_DIR/{a,a2,b}/<pose>/shot-00000.ppm
# (a2 repeats A: the run-to-run noise floor; exposure is fixed), then the difference table. ENV_B="K=V ..." applies to B.
set -uo pipefail
OUT=$(realpath -m "$1"); A=$2; B=$3
. "$(dirname "$0")/swarm_pose.sh"
for p in ${4:-owner valley-trees vv014 olympus-air}; do
  for k in a a2 b; do
    [ $k = b ] && { bin=$B; e=${ENV_B:-}; } || { bin=$A; e=; }
    mkdir -p "$OUT/$k/$p"; : > "$OUT/$k/$p/shot-00000.ppm"  # never compare a picture of an earlier run
    tools/gpu-lock --shared timeout 240 env $e "$bin" --headless --no-hud --size 1920x1080 --shots 0 --shots-dir "$OUT/$k/$p" \
      --warm "${WARM:-250}" $(pose $p) $FULL --exif 8,0.0025,100 > "$OUT/$k/$p/log.txt" 2>&1 || echo "FAIL $k $p" &
  done
done
wait
python3 bench/swarm_diff.py "$OUT"
