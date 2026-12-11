#!/usr/bin/env bash
# S14 timing run. Run directly, NOT inside gpu-lock: every chunk (one target, one sun, a few
# frames of the approach) takes its own short exclusive `gpu-lock` hold, capped by `timeout`.
#   ./bench.sh [quick] [tag]
# Inside each hold, nvidia-smi samples power state and clock every 100 ms into
# out/s14/pstate-<tag>.csv (appended; stopped before the hold ends); analyze.py keeps only
# frames rendered at full clock.
set -uo pipefail
cd "$(dirname "$0")"
OUT=../../out/s14
mkdir -p "$OUT"
BIN=${CARGO_TARGET_DIR:-/data/stw/cargo-target/s14}/release/s14-shrubland
Q=""
NF=60
STEP=10
if [ "${1:-}" = "quick" ]; then Q="quick"; NF=20; shift; fi
TAG=${1:-base}
rm -f "$OUT/bench-$TAG.jsonl" "$OUT/pstate-$TAG.csv"
for t in sage oak; do
  for s in Side Hot; do
    for ((f = 0; f < NF; f += STEP)); do
      echo "== $(date +%T) $t $s frames $f..$((f + STEP))"
      ../../tools/gpu-lock bash -c "
        nvidia-smi --query-gpu=timestamp,pstate,clocks.gr,clocks.max.gr,utilization.gpu --format=csv,noheader -lms 100 >> '$OUT/pstate-$TAG.csv' &
        SMI=\$!
        echo \"load: \$(cut -d' ' -f1-3 /proc/loadavg)  sessions: \$(who | wc -l)\"
        timeout 300 '$BIN' bench $Q tag=$TAG target=$t sun=$s frames=$f..$((f + STEP))
        kill \$SMI" || echo "!! chunk failed: $t $s $f"
    done
  done
done
echo "== $(date +%T) done"
