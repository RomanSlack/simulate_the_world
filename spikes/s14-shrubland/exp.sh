#!/usr/bin/env bash
# S14b experiment runner (correctness only, shared GPU-lock holds via queue.sh). Run directly:
#   ./exp.sh NAME "line1" "line2" ...     e.g. ./exp.sh e10 "gonio quick only=sage level=2"
# Environment (S14_L2, S14_LOD, S14_MTAB, ...) passes through. Outputs go to out/s14b/NAME;
# the baseline L0/L1 goniometer rows are copied in first so level-2 runs compare against them.
set -uo pipefail
cd "$(dirname "$0")"
NAME=$1; shift
OUT=../../out/s14b/$NAME
mkdir -p "$OUT"
[ -f "$OUT/gonio-quick.json" ] || cp ../../out/s14b/base/gonio-quick.json "$OUT/" 2>/dev/null
[ -f "$OUT/gonio.json" ] || cp ../../out/s14b/base-full/gonio.json "$OUT/" 2>/dev/null
LIST=$OUT/todo.txt
: > "$LIST"
for l in "$@"; do echo "$l" >> "$LIST"; done
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/data/stw/cargo-target/shrub2}
export S14_OUT=$(realpath "$OUT")
./queue.sh shared "$LIST" >> "$OUT/log.txt" 2>&1
echo "done: $OUT"
