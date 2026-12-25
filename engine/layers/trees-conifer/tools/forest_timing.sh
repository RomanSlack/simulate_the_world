#!/bin/bash
# Exclusive timing of the stand pass at the vv014 telephoto view (trees-conifer-0016), on the pod:
#   tools/remote layers/trees-conifer/tools/forest_timing.sh OUT
# Runs with and without --forest under the exclusive lock, 600 frames each, sampling the GPU
# clock every 100 ms so only full-clock timings are trusted (AGENTS.md).
set -euo pipefail
OUT=${1:?out dir}
cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A8 || [ "${PIPESTATUS[0]}" = 0 ]
BIN=$CARGO_TARGET_DIR/release/stw
mkdir -p "$OUT"
run() { # name extra
  mkdir -p "$OUT/$1"
  tools/gpu-lock bash -c "nvidia-smi --query-gpu=timestamp,clocks.gr,clocks.max.gr,pstate,utilization.gpu --format=csv,noheader -lms 100 > '$OUT/$1/clocks.csv' & S=\$!; timeout 300 '$BIN' --headless --no-hud --materials analytic --trees --stand 40.6646,-111.8356,100,9.9 --utc 2008-06-12T00:52 --size 1920x1285 --fov 16.2 --shots 0 --warm 600 --shots-dir '$OUT/$1' --stats '$OUT/$1/stats.jsonl' $2 > '$OUT/$1/log.txt' 2>&1; kill \$S" || echo "$1 failed"
}
run forest --forest
run base ""
