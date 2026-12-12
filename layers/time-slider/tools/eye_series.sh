#!/bin/bash
# time-slider-0003: twilight-to-night series at the owner pose, human eye vs camera, with
# stats. Usage: eye_series.sh OUT TAG [observer...]. Run through tools/remote.
set -uo pipefail
OUT=${1:-out/eye}; TAG=${2:-a}; shift 2 || true
OBS=("$@"); [ ${#OBS[@]} -eq 0 ] && OBS=(eye camera)
mkdir -p $OUT
CARGO_BUILD_JOBS=32 nice -n 10 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A9 | head -40
BIN=$CARGO_TARGET_DIR/release/stw
P=(--clouds --trees --grass --materials analytic --stand 40.701214,-111.858794,240,4 --size 640x360 --shots 0 --warm 400 --headless --no-hud)
for o in "${OBS[@]}"; do for t in 03:10 03:30 03:45 04:00 04:20 05:00 07:30; do
  n=${TAG}_${o}_${t/:/}
  tools/gpu-lock --shared timeout -k 10 300 $BIN "${P[@]}" --observer $o --utc 2012-06-26T$t --stats $OUT/$n.jsonl --shots-dir $OUT/$n > $OUT/$n.log 2>&1 || echo "$n failed"
done; done
