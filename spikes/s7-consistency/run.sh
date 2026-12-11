#!/usr/bin/env bash
# Full S7 measurement set (no GPU timings are reported, so no GPU lock needed).
#   ./run.sh          full: CPU contract over 10^4 nodes per level, both zooms at 1080p, 4 variants
#   ./run.sh --quick  about 1 minute: 500 nodes per level, 960x540, fewer frames
# Writes ../../out/s7/. Then: python3 charts.py
set -euo pipefail
cd "$(dirname "$0")"
Q=${1:-}
cargo build --release
BIN=./target/release/s7-consistency
$BIN contract $Q 2>&1 | grep -v '^ *$' | tail -45
SAVE=$(seq -s, 0 24 479)
for path in dive orbit; do
  for v in s1 zm morph zm-morph; do
    echo "== zoom $path $v  load: $(cut -d' ' -f1-3 /proc/loadavg)"
    EXTRA=""
    if [ "$path" = dive ] && [ -z "$Q" ] && { [ "$v" = s1 ] || [ "$v" = zm-morph ]; }; then EXTRA="--video"; fi
    $BIN zoom --path $path --variant $v $Q --save "$SAVE" $EXTRA 2>&1 | grep -E '^wrote|"pop_over_motion_terrain"|"lod_dY_signed_mean"'
  done
done
