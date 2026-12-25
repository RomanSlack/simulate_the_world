#!/bin/bash
# Short fixed-step 1080p50 recordings for judging motion (every frame drawn once, a pure
# function of the pose and clock, however busy the GPU is). Runs on the pod:
#   STW_WIND=6,-4 tools/remote layers/wind/tools/clip.sh OUT.mp4 VIEW [seconds] [stw flags...]
# VIEW: meadow | cottonwood | conifer | "--stand ...". Leave STW_WIND unset for the default
# breeze; 0,0 is calm. Two extra seconds warm the caches and are cut.
set -euo pipefail
OUT=$(realpath -m "$1"); V=$2; S=${3:-4}; shift 3 || shift $#
mkdir -p "$(dirname "$OUT")"
P=40.701214,-111.858794
UTC=2012-06-25T18:30
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
case $V in
  meadow) A="--stand $P,156,-8 --utc $UTC";;
  cottonwood) A="--stand ${TREE:-40.69656,-111.86103,200,8} --fov ${FOV:-30} --utc $UTC";;
  conifer) A="--stand ${CONIFER:-40.6405,-111.7185,186,6} --fov ${FOV:-22} --utc $UTC";;
  *) A="$V";;
esac
# Scratch off the synced folder, one file per output path, overwritten by the next run.
mkdir -p /dev/shm/wind-raw; RAW="/dev/shm/wind-raw/$(echo "${OUT%.mp4}" | tr / _).raw.mp4"
# A full shared GPU gives black frames and exit 0, so check the log and try again.
for try in 1 2 3 4; do
  STW_RECORD_CRF=${CRF:-10} tools/gpu-lock --shared timeout 280 "$CARGO_TARGET_DIR/release/stw" --headless --no-hud --once \
    --size 1920x1080 $A $FULL --clock-rate "${RATE:-1}" --step 2 --frames 0:$(( (S + 2) * 100 )) --record "$RAW" --record-fps 50 "$@" > "$OUT.log" 2>&1 \
    || { tail -5 "$OUT.log"; exit 1; }
  grep -q "Out of Memory" "$OUT.log" || break
  [ $try = 4 ] && { echo "out of GPU memory: $OUT"; exit 1; }
  sleep 15
done
ffmpeg -v error -y -ss 2 -i "$RAW" -c:v libx264 -preset slow -crf "${CRF2:-14}" -pix_fmt yuv420p -threads 4 "$OUT"
ls -la "$OUT"
