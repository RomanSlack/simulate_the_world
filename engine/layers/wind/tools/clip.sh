#!/bin/bash
# Short live 1080p recordings for judging motion. Runs on the pod:
#   STW_WIND=6,-4 tools/remote layers/wind/tools/clip.sh OUT.mp4 VIEW [seconds] [stw flags...]
# VIEW: meadow | cottonwood | conifer. Leave STW_WIND unset for the default breeze; 0,0 is calm.
set -euo pipefail
OUT=$(realpath -m "$1"); V=$2; S=${3:-5}; shift 3 || shift $#
mkdir -p "$(dirname "$OUT")"
P=40.701214,-111.858794
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
case $V in
  meadow) A="--stand $P,156,-8 --utc 2012-06-25T18:30 $FULL";;
  cottonwood) A="--stand 40.69766,-111.86050,200,6 --fov 40 --utc 2012-06-25T18:30 $FULL";;
  conifer) A="--stand ${CONIFER:-40.6405,-111.7185,186,6} --fov 22 --utc 2012-06-25T18:30 $FULL";;
  *) A="$V $FULL";;
esac
export STW_RECORD_CRF=${STW_RECORD_CRF:-14}
printf '%s quit\n' "$S" > "$OUT.txt"
rm -f "$OUT"
tools/gpu-lock --shared timeout 240 "$CARGO_TARGET_DIR/release/stw" --headless --no-hud --size 1920x1080 $A \
  --clock-rate "${RATE:-1}" --pace 30 --input-script "$OUT.txt" --record "$OUT" --record-width 1920 --record-fps 30 "$@" > "$OUT.log" 2>&1 \
  || { tail -5 "$OUT.log"; exit 1; }
rm -f "$OUT.txt"; ls -la "$OUT"
