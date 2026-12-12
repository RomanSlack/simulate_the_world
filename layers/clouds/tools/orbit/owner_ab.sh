#!/bin/bash
# clouds-0021: is the owner view unchanged? Renders the owner pose (Valley View date) three
# times at 1920x1080: branch default (A), branch with ica=0 (B = main's code path: the
# independent-column and slab terms are skipped exactly), and B again (noise). Each its own
# short shared gpu-lock hold. Compare with owner_diff.py.
#   owner_ab.sh OUT
set -uo pipefail
OUT=$1
CARGO_BUILD_JOBS=24 nice -n 10 cargo build --release -p stw-app 2>&1 | grep -E "^error|Finished"
BIN=$CARGO_TARGET_DIR/release/stw
ARGS=(--headless --no-hud --clouds --trees --grass --materials analytic --stand 40.701214,-111.858794,156,0 --eye 2
      --utc 2012-06-25T21:00 --size 1920x1080 --shots 0 --warm 64)
mkdir -p $OUT
for run in A:1000 B1:0 B2:0; do
  n=${run%%:*} ica=${run#*:}
  [ -s $OUT/$n/shot-00000.ppm ] && continue
  STW_CLOUDS_SETTINGS=ica=$ica tools/gpu-lock --shared timeout -k 10 300 $BIN "${ARGS[@]}" --shots-dir $OUT/$n > $OUT/$n.log 2>&1 || echo "$n failed"
done
