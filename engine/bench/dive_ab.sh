#!/bin/bash
# The same Dive stills from one binary with a switch off and on (lane fast-dive), every layer on.
# Runs on the pod: bench/dive_ab.sh OUT_DIR SWITCH "FRAMES" [extra stw flags...]
# a, a2: SWITCH=0 twice (the noise floor); b: SWITCH=1. One process per still: the frames lie far
# apart, and the conifer map stays behind after a jump. Per-pass times are shared-lock numbers.
# Exposure is fixed, as in the perf lane's pairs. FRAMES may hold `owner`, the stand view where nothing may change.
set -uo pipefail
OUT=$(realpath -m "$1"); SW=$2; FRAMES=$3; shift 3; mkdir -p "$OUT"
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
for f in $FRAMES; do
  case $f in
    owner) where="--stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00 --shots 0" ;;
    *) where="--path dive-orbit-to-summit --shots $f" ;;
  esac
  for k in ${KINDS:-a a2 b}; do
    d=$OUT/$k/$f; mkdir -p "$d"
    [ $k = b ] && v=1 || v=0
    tools/gpu-lock --shared env "$SW=$v" STW_NEEDLES_LOG=1 STW_TALUS_LOG=1 timeout 170 "$BIN" --headless --no-hud --size 1920x1080 \
      --shots-dir "$d" --warm "${WARM:-250}" --exif 8,0.0025,100 --per-pass --stats "$d/stats.jsonl" $where $FULL "$@" > "$d/log.txt" 2>&1 \
      && echo "ok $k $f" || echo "FAIL $k $f: $(tail -1 "$d/log.txt" | cut -c1-200)"
  done
done
python3 bench/dive_ab.py "$OUT" $FRAMES
