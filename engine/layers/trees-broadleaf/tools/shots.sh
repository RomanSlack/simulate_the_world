#!/bin/bash
# Live-engine stills for trees-broadleaf (run on the pod: tools/remote layers/trees-broadleaf/tools/shots.sh OUT).
# Builds apps/stw, then renders the Valley View standpoint at several headings and a
# standpoint by Mill Creek, each with --trees. Output: OUT/<name>/shot-00000.ppm and log.
set -euo pipefail
OUT=${1:?out dir}
EXTRA=${2:-}
cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A8 || [ "${PIPESTATUS[0]}" = 0 ]
BIN=$CARGO_TARGET_DIR/release/stw
mkdir -p "$OUT"
shot() { # name lat,lon,heading,eye
  mkdir -p "$OUT/$1"
  tools/gpu-lock --shared timeout 240 "$BIN" --headless --no-hud --stand "$2" --utc 2012-06-25T21:00 \
    --shots 0 --warm 48 --shots-dir "$OUT/$1" --trees $EXTRA > "$OUT/$1/log.txt" 2>&1 || echo "$1 failed"
}
shot h156 40.701214,-111.858794,156,2
shot h300 40.701214,-111.858794,300,2
shot creek 40.6972,-111.8597,190,2
shot creeknear 40.6961,-111.8612,195,2
