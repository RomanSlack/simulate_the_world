#!/bin/bash
# Exclusive timing of trees_conifer.stand at vv014 (solved pose) and the owner view
# (trees-conifer-0034), pod only: tools/remote layers/trees-conifer/tools/spire_timing.sh OUT
# 400 frames each under the exclusive lock, GPU clock sampled every 100 ms; spire_timing.py
# keeps frames taken at >= 90% of the max clock.
set -euo pipefail
OUT=$(realpath -m ${1:?out dir})
cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A8 || true
BIN=$CARGO_TARGET_DIR/release/stw
export STW_TERRAIN_PAGES=${STW_TERRAIN_PAGES:-$STW_DATA/derived/terrain/v4}
run() { # name, stw flags
  local n=$1; shift
  mkdir -p "$OUT/$n"
  tools/gpu-lock bash -c "nvidia-smi --query-gpu=timestamp,clocks.gr,clocks.max.gr --format=csv,noheader -lms 100 > '$OUT/$n/clocks.csv' & S=\$!; timeout -k 10 300 '$BIN' --headless --no-hud --materials analytic --trees --forest --rock --shots 0 --warm 400 --shots-dir '$OUT/$n' --stats '$OUT/$n/stats.jsonl' $* > '$OUT/$n/log.txt' 2>&1; kill \$S" || echo "$n failed"
}
[ "${ONLY:-vv014}" = vv014 -o -z "${ONLY+x}" ] && run vv014 --stand 40.684627,-111.797970,145.630,14.640 --eye 5 --fov 16.2 --size 1920x1285 --utc 2008-06-12T00:52
[ "${ONLY:-owner}" = owner -o -z "${ONLY+x}" ] && run owner --stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00 --size 1920x1080 --fov 40
true
