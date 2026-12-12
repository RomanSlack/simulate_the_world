#!/bin/bash
# Grass flicker measurement on the Valley View walk (bench/paths/valley-walk.path.toml).
# Usage: layers/grass/tools/flicker.sh OUT_DIR [extra stw args]   (RECS selects recordings)
#   walk / static         1920x1080, frames 300:600 (walking, turning) / 20:150 (standing,
#                         wind only), --grass: flicker.py second-difference metric
#   base_walk/base_static the same without grass
#   ref                   frames 300:450 at 1920x1080 and at 3840x2160 (STW_GRASS_PPR_SCALE
#                         0.5): flicker_ref.py temporal aliasing against the supersampled frames
#   tflick                frames 300:450: 16-spp truth (STW_REF_SPP, render-core-0012), TAA on
#                         and TAA off, scored by apps/stw/tools/flicker_vs_ref.py (tflick, mae,
#                         bias against the truth of the same configuration)
# Lossless luma (STW_RECORD_CRF=0); each recording is its own gpu-lock --shared hold; the
# lossless files are replaced by a full-resolution 960x540 crop of the ground (.small.mp4).
set -euo pipefail
OUT=$1; shift
mkdir -p "$OUT"
BIN=${CARGO_TARGET_DIR:-target}/release/stw
rec() { # name frames extra...
  local name=$1 fr=$2; shift 2
  STW_RECORD_CRF=0 tools/gpu-lock --shared "$BIN" --headless --no-hud --path bench/paths/valley-walk.path.toml \
    --utc 2012-06-25T21:00 --frames "$fr" --record "$OUT/$name.mp4" "$@" > "$OUT/$name.log" 2>&1 || { tail -5 "$OUT/$name.log"; return 1; }
}
small() { # keep a crop that shows flicker at full resolution, drop the lossless file
  ffmpeg -loglevel error -y -i "$OUT/$1.mp4" -vf crop=960:540:480:480 -c:v libx264 -crf 20 -pix_fmt yuv420p "$OUT/$1.small.mp4"
  rm -f "$OUT/$1.mp4"
}
d2() { python3 layers/grass/tools/flicker.py "$OUT/$1.mp4" --label "$1" | tee -a "$OUT/flicker.jsonl"; }
for v in ${RECS:-walk static}; do
  case $v in
    walk) rec walk 300:600 --grass "$@"; d2 walk; small walk ;;
    static) rec static 20:150 --grass "$@"; d2 static; small static ;;
    base_walk) rec base_walk 300:600 "$@"; d2 base_walk; small base_walk ;;
    base_static) rec base_static 20:150 "$@"; d2 base_static; small base_static ;;
    ref)
      rec ref_1080 300:450 --grass "$@"
      STW_GRASS_PPR_SCALE=0.5 rec ref_2160 300:450 --grass --size 3840x2160 "$@"
      python3 layers/grass/tools/flicker_ref.py "$OUT/ref_1080.mp4" "$OUT/ref_2160.mp4" --label ref | tee -a "$OUT/flicker.jsonl"
      rm -f "$OUT/ref_1080.mp4" "$OUT/ref_2160.mp4" ;;
    tflick)
      STW_REF_SPP=16 rec truth 300:450 --grass --taa off "$@"
      rec taa 300:450 --grass --taa on "$@"
      rec noaa 300:450 --grass --taa off "$@"
      python3 apps/stw/tools/flicker_vs_ref.py "$OUT/truth.mp4" "$OUT/taa.mp4" "$OUT/noaa.mp4" | tee -a "$OUT/tflick.jsonl"
      ffmpeg -loglevel error -y -i "$OUT/truth.mp4" -vf "select=eq(n\,75)" -frames:v 1 "$OUT/truth75.png"
      ffmpeg -loglevel error -y -i "$OUT/taa.mp4" -vf "select=eq(n\,75)" -frames:v 1 "$OUT/taa75.png"
      rm -f "$OUT/truth.mp4" "$OUT/taa.mp4" "$OUT/noaa.mp4" ;;
  esac
done
