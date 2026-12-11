#!/usr/bin/env bash
# Every S13 GPU measurement, each step its own short gpu-lock hold (AGENTS.md: about 5 minutes at most).
# Correctness runs take the shared lock; timing runs (bench.sh) the exclusive lock.
# Usage: ./run-all.sh [step...]   steps: structure stills ladder bench pop shimmer wind (default: all)
set -uo pipefail
cd "$(dirname "$0")"
BIN=${BIN:-${CARGO_TARGET_DIR:-/data/stw/cargo-target/meadow2}/release/s13b-meadow}
LOCK=/home/roman/simulate_the_world/tools/gpu-lock
OUT=${S13_OUT:-/data/stw/out/s13b}
LOG=$OUT/run-all.log
STEPS=${*:-structure stills ladder bench pop shimmer wind}
say() { echo "[$(date +%H:%M:%S)] $*" | tee -a "$LOG"; }
for step in $STEPS; do
  case $step in
    structure)
      say structure; $LOCK --shared "$BIN" structure 2>&1 | tee -a "$LOG" | grep -E "stats|kgap|recoll|hotspot:|measured|panic" ;;
    stills)
      for d in 300 50 5 0.5; do
        say "still $d"; $LOCK --shared "$BIN" still "$d" --tag "still-a-cam-$d" 2>&1 | grep -E "still|panic" | tee -a "$LOG"
      done ;;
    ladder)
      say ladder; ./ladder.sh a,b cam,eye 10000,2000,300,50,5,0.5,0.1 2>&1 | tee -a "$LOG" ;;
    bench)
      # one exclusive hold per configuration
      say "bench base"; $LOCK ./bench.sh base "" 2>&1 | tee -a "$LOG"
      say "bench eye"; $LOCK ./bench.sh eye "--eye" 2>&1 | tee -a "$LOG"
      say "bench sunb"; $LOCK ./bench.sh sunb "--sun b" 2>&1 | tee -a "$LOG" ;;
    pop)
      for o in cam eye; do
        e=""; [ "$o" = eye ] && e="--eye"
        say "pop $o"; $LOCK --shared "$BIN" pop --frames 600 --tag "$o" $e 2>&1 | grep -E "^pop|panic" | tail -2 | tee -a "$LOG"
      done ;;
    shimmer)
      for d in 10000 2000 300 50 5 0.5 0.1; do
        say "shimmer $d"; $LOCK --shared "$BIN" shimmer --quick --dists "$d" 2>&1 | grep -E "shimmer|panic" | tee -a "$LOG"
      done ;;
    wind)
      say wind; $LOCK --shared "$BIN" wind --frames 24 --spp 16 2>&1 | grep -E "wind frame 23|panic" | tee -a "$LOG" ;;
  esac
done
say done
