#!/usr/bin/env bash
# S13 distance ladder: engine and brute-force reference per view, one short shared GPU lock hold per call
# (each call does at most --budget seconds of reference sampling and resumes where the last one stopped).
# Usage: ./ladder.sh [suns] [observers] [distances] [extra args...]
#   e.g. ./ladder.sh a,b cam,eye 10000,2000,300,50,5,0.5,0.1 --spp 128
set -euo pipefail
cd "$(dirname "$0")"
BIN=${BIN:-${CARGO_TARGET_DIR:-/data/stw/cargo-target/meadow2}/release/s13b-meadow}
LOCK=/home/roman/simulate_the_world/tools/gpu-lock
SUNS=${1:-a,b}; OBS=${2:-cam,eye}; DISTS=${3:-10000,2000,300,50,5,0.5,0.1}
shift 3 || shift $#
for s in ${SUNS//,/ }; do
  for o in ${OBS//,/ }; do
    for d in ${DISTS//,/ }; do
      for i in $(seq 1 40); do
        # timeout: a hung reference dispatch (Xid 109) must not keep the shared lock
        out=$($LOCK --shared timeout 260 "$BIN" ladder --suns "$s" --obs "$o" --dists "$d" --budget 200 "$@" 2>&1 || true)
        echo "$out" | grep -E "^ladder|panic|rror" || true
        echo "$out" | grep -q "LADDER MORE" || break
      done
    done
  done
done
