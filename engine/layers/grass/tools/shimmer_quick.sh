#!/bin/bash
# Quick shimmer check against a 16-sample reference with the same poses, June midday, 60 frames.
#   layers/grass/tools/shimmer_quick.sh OUT_DIR [stw binary]
# Prints flicker_vs_ref.py scores (tflick: frame-to-frame error against the reference; lower is
# better). For a before/after, run it with both binaries: each has its own reference.
set -euo pipefail
out=$(realpath -m "$1"); bin=${2:-$CARGO_TARGET_DIR/release/stw}
mkdir -p "$out"
export STW_RECORD_CRF=0
for name in reference native; do
  taa=on; spp=0; [ $name = reference ] && { taa=off; spp=16; }
  STW_REF_SPP=$spp tools/gpu-lock --shared timeout 280 "$bin" --headless --no-hud --size 1920x1080 --window 1920x1080 \
    --step 2 --record-fps 50 --record "$out/$name.mp4" --utc 2012-06-25T21:00 --grass --trees --shrubs --forest --rock \
    --materials analytic --sky-vis --near-shadows --taa $taa --path layers/grass/tools/shimmer.path.toml --frames ${FRAMES:-0:72} \
    --exif 8,0.002,100 > "$out/$name.log" 2>&1 || { tail -5 "$out/$name.log"; exit 1; }
  ffmpeg -v error -y -ss 0.4 -i "$out/$name.mp4" -c:v libx264 -crf 0 -preset ultrafast "$out/$name-cut.mp4"
done
python3 apps/stw/tools/flicker_vs_ref.py "$out/reference-cut.mp4" "$out/native-cut.mp4" "$out/native-cut.mp4"
