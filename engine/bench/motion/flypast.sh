#!/bin/bash
# Far conifers in fast sideways flight against the truth (flypast.py, README here). Runs on the pod:
#   STW_REMOTE_WT=/root/wt tools/remote bench/motion/flypast.sh OUT_DIR [arm ...]
# Arms: mask (which pixels are mapped trees), truth (16 samples per frame), still (each scored frame
# held for 48 frames with TAA), on, off (crowns moved by their own distance, or by the ground behind).
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
ARMS=("$@"); [ ${#ARMS[@]} -gt 0 ] || ARMS=(mask truth still on off)
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
STEP=${STEP:-2}; LAST=${LAST:-100}
FULL=(--headless --no-hud --size 1920x1080 --path "${FLYPATH:-bench/motion/flypast.path.toml}" --clouds-profile valley-view
  --trees --grass --shrubs --rock --forest --materials analytic --sky-vis --near-shadows --aod 0.05 --wb scene
  --response dorf --no-vignetting --exif 8,0.002,100 --utc 2012-06-25T21:00)
for a in "${ARMS[@]}"; do
  taa=on; env=(STW_WARM_START=1 STW_RECORD_CRF=0)
  case $a in
    mask) taa=off; env+=(STW_STAND_DEBUG=20 STW_MOTION_DUMP="$OUT/mask") ;;
    truth) taa=off; env+=(STW_REF_SPP=16) ;;
    off) env+=(STW_SPIRE_MOTION=0) ;;
    px*) env+=(STW_STAND_DEBUG=20 STW_STAND_DEBUG_THR="${a#px}") ;;
  esac
  run=(--once --frames "0:$LAST" --step "$STEP" --record-fps 50 --record "$OUT/$a.mp4")
  [ "$a" = still ] && run=(--shots "$((LAST / 2)),$((LAST - STEP))" --shots-dir "$OUT/still" --warm 48)
  env "${env[@]}" tools/gpu-lock --shared timeout 280 "$BIN" "${FULL[@]}" --taa "$taa" "${run[@]}" > "$OUT/$a.log" 2>&1 \
    || { echo "FAIL $a: $(tail -2 "$OUT/$a.log" | cut -c1-300)"; continue; }
  echo "ok $a"
done
