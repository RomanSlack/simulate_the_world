#!/bin/bash
# Far grass at the three review poses, old and new from one binary (ADR 0181), one render at a time.
# On the pod: tools/remote layers/grass/tools/sward_shots.sh OUT "owner owner-lowsun" "0 1" [stw flags]
# Variant 0: canopy and wisps, 1: standing layer, 7: 10 m distance bands for tools/bands.py.
set -uo pipefail
OUT=$1; VIEWS=$2; VARS=$3; shift 3; raw=/root/sward-raw; mkdir -p "$OUT" "$raw" # one image, overwritten
BIN=${STW_BIN:-$CARGO_TARGET_DIR/release/stw}
P=40.701214,-111.858794
for v in $VIEWS; do
  case $v in
    owner) A="--stand $P,156,2 --utc 2012-06-25T21:00";;
    owner-lowsun) A="--stand $P,120,4 --utc 2012-06-26T01:45";;
    back-lowsun) A="--stand $P,300,-2 --utc 2012-06-26T01:45";;
    valley-trees) A="--stand $P,200,1 --fov 15 --utc 2012-06-25T21:00";;
    owner-ground) A="--stand $P,156,-35 --utc 2012-06-25T21:00";;
    air) A="--stand $P,156,-12 --eye 60 --utc 2012-06-25T21:00";;
    olympus-air) A="--stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30";;
  esac
  for k in $VARS; do
    export STW_SWARD=$([ "$k" = 1 ] && echo 1 || echo 0)
    if [ "$k" = 7 ]; then export STW_GRASS_DEBUG=7; else unset STW_GRASS_DEBUG; fi
    if tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots 0 --shots-dir "$raw" --warm "${WARM:-120}" \
      --clouds --trees --grass --shrubs --rock --forest --materials analytic $A "$@" > "$OUT/$v-$k.txt" 2>&1
    then python3 -c "from PIL import Image; Image.open('$raw/shot-00000.ppm').save('$OUT/$v-$k.jpg', quality=92, subsampling=0)" && echo "ok $v-$k"
    else echo "FAIL $v-$k"; tail -4 "$OUT/$v-$k.txt"; fi
  done
done
