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
RAW="${OUT%.mp4}.raw.mp4"
# A full GPU gives black frames and exit 0, so wait for room and check the log.
for _ in $(seq 60); do
  [ "$(nvidia-smi --query-gpu=memory.free --format=csv,noheader,nounits)" -gt 8000 ] && break; sleep 3
done
STW_RECORD_CRF=${CRF:-10} tools/gpu-lock --shared timeout 280 "$CARGO_TARGET_DIR/release/stw" --headless --no-hud --once \
  --size 1920x1080 $A $FULL --clock-rate "${RATE:-1}" --step 2 --frames 0:$(( (S + 2) * 100 )) --record "$RAW" --record-fps 50 "$@" > "$OUT.log" 2>&1 \
  || { tail -5 "$OUT.log"; exit 1; }
if grep -q "Out of Memory" "$OUT.log"; then echo "out of GPU memory: $OUT"; rm -f "$RAW"; exit 1; fi
ffmpeg -v error -y -ss 2 -i "$RAW" -c:v libx264 -preset slow -crf "${CRF2:-14}" -pix_fmt yuv420p -threads 4 "$OUT"
rm -f "$RAW"; ls -la "$OUT"
