#!/usr/bin/env bash
# Correctness smoke (about 1 min): accuracy on 3 frames, then 40 frames of arms a and b.
# Run under tools/gpu-lock --shared. Prints the wgpu error count of each run.
set -uo pipefail
cd "$(dirname "$0")"
BIN=${CARGO_TARGET_DIR:-/data/stw/cargo-target/light2-s11}/release/s11-shadows
OUT=../../out/s11/${1:-smoke}
mkdir -p "$OUT"
"$BIN" --accuracy --frames 500,700,701,900,1300 --out "$OUT" > "$OUT/stdout-accuracy.json" 2> "$OUT/stderr-accuracy.txt"
F=$(seq -s, 1300 1340)
"$BIN" --arm a --frames "$F" --no-images --out "$OUT" > "$OUT/stdout-a.json" 2> "$OUT/stderr-a.txt"
"$BIN" --arm b --frames "$F" --no-images --out "$OUT" > "$OUT/stdout-b.json" 2> "$OUT/stderr-b.txt"
grep -c "wgpu error" "$OUT"/stderr-*.txt
