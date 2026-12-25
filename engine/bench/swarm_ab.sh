#!/bin/bash
# Same-pose stills from two builds for image differences (perf lane). Runs on the pod, shared lock.
# bench/swarm_ab.sh OUT_DIR BIN_A BIN_B ["POSES"]: writes OUT_DIR/{a,b,a2}/<pose>/shot-00000.ppm
# (a2 repeats A: the run-to-run noise floor), then the difference table. ENV_B="K=V ..." applies to B.
set -uo pipefail
OUT=$(realpath -m "$1"); A=$2; B=$3
SHOT=1 WARM=${WARM:-200} POSES="${4:-owner vv014 olympus-air}" BIN=$A bench/swarm_perf.sh "$OUT/a" > "$OUT.a.txt" 2>&1 &
SHOT=1 WARM=${WARM:-200} POSES="${4:-owner vv014 olympus-air}" BIN=$A bench/swarm_perf.sh "$OUT/a2" > "$OUT.a2.txt" 2>&1 &
env ${ENV_B:-X=1} SHOT=1 WARM=${WARM:-200} POSES="${4:-owner vv014 olympus-air}" BIN=$B bench/swarm_perf.sh "$OUT/b" > "$OUT.b.txt" 2>&1 &
wait
python3 bench/swarm_diff.py "$OUT"
