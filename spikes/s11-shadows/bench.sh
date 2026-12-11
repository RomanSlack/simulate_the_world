#!/usr/bin/env bash
# One S11 timing run (one arm, a few minutes at most), under the exclusive GPU lock:
#   for arm in a a1 b-nograss b-half b-rest b; do ../../tools/gpu-lock ./bench.sh q2 $arm --quick; done
# Writes ../../out/s11/<tag>/{frames,summary,stdout,stderr}-<arm>.* and appends load to load.txt.
set -uo pipefail
cd "$(dirname "$0")"
TAG=$1
ARM=$2
shift 2
BIN=${CARGO_TARGET_DIR:-/data/stw/cargo-target/light2-s11}/release/s11-shadows
OUT=../../out/s11/$TAG
mkdir -p "$OUT"
{ echo "== $ARM $(date -Is)"; uptime; nvidia-smi --query-gpu=pstate,clocks.gr,memory.used,utilization.gpu --format=csv,noheader; } >> "$OUT/load.txt"
"$BIN" --arm "$ARM" --out "$OUT" "$@" > "$OUT/stdout-$ARM.json" 2> "$OUT/stderr-$ARM.txt" || echo "arm $ARM failed" >&2
