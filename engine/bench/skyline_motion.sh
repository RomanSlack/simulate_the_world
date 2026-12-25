#!/bin/bash
# lane skyline: 60 successive frames (0.6 s) of bench/paths/skyline.path.toml, lossless, and how much the pixels just above the
# ridge line change from frame to frame. BIN=stw bench/skyline_motion.sh OUT_DIR [stw flags]
set -uo pipefail
cd "$(dirname "$0")/.."
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
STW_WARM_START=1 STW_RECORD_CRF=0 tools/gpu-lock --shared timeout 400 "$BIN" --headless --no-hud --path skyline --planet wgs84 --once --frames 100:220 --step 1 \
  --clouds --clouds-profile valley-view --trees --grass --shrubs --rock --forest --materials analytic --taa on --near-shadows --sky-vis --aod 0.05 \
  --response dorf --no-vignetting --wb scene --size 1920x1080 --utc 2012-06-25T21:00 --record "$OUT/f.mp4" --record-fps 50 "$@" > "$OUT/log.txt" 2>&1 || tail -4 "$OUT/log.txt" | cut -c1-300
ffmpeg -loglevel error -y -i "$OUT/f.mp4" -vf "select=gte(n\,60)" -vsync 0 "$OUT/f%03d.png"; ls "$OUT" | wc -l
