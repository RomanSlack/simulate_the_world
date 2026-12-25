#!/bin/bash
# Great wall review poses (ADR 0190), 2 m to 1.5 km. On the pod:
#   STW_REMOTE_WT=/root/wt tools/remote layers/terrain-micro/tools/wall_views.sh OUT "pose pose..." [stw flags]
# One process per pose, one after the other, shared GPU lock, no timing claims. Raw frames stay on
# the pod in $RAW. "NAME=LAT,LON,HEAD,PITCH:EYE:FOV" adds a free pose. UTC, WARM, SIZE override.
set -uo pipefail
OUT=$(realpath -m "$1"); VIEWS=$2; shift 2; mkdir -p "$OUT"
RAW=${RAW:-/root/wall-raw}/$(basename "$OUT")
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
declare -A POSE=(
  [sundial]=40.60617,-111.69317,145,5:1.7:22 [near]=40.6566,-111.7722,95,-10:20:50 [mid]=40.6575,-111.7765,100,5:120:45
  [W1]=40.657519,-111.769692,112,15:1.7:60 [W4]=40.649843,-111.766001,45,12:1.7:60 [air]=40.6560,-111.7900,95,-8:300:45
)
for v in $VIEWS; do
  case $v in *=*) n=${v%%=*}; p=${v#*=} ;; *) n=$v; p=${POSE[$v]:-} ;; esac
  mkdir -p "$RAW/$n"
  if [ "$n" = blanche ]; then where=(--scene blanche-golden)
  else IFS=: read -r s e f <<< "$p"; where=(--stand "$s" --eye "$e" --fov "$f" --utc "${UTC:-2012-06-25T22:00}"); fi
  tools/gpu-lock --shared timeout 300 "$BIN" --headless --no-hud --shots 0 --shots-dir "$RAW/$n" --warm "${WARM:-120}" --size "${SIZE:-1600x1000}" "${where[@]}" $FULL "$@" > "$RAW/$n/log.txt" 2>&1 \
    || { echo "FAIL $n: $(tail -3 "$RAW/$n/log.txt" | cut -c1-500)"; continue; }
  grep -m1 -A3 "wgpu error" "$RAW/$n/log.txt"
  python3 -c "from PIL import Image; Image.open('$RAW/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && echo "ok $n"
  grep "walls:" "$RAW/$n/log.txt" | tail -2
done
