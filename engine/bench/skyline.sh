#!/bin/bash
# lane skyline: forested ridge lines, all stills in one process (bench/paths/skyline.path.toml), on the pod.
# BIN=copy/of/stw bench/skyline.sh OUT_DIR "views" [stw flags]; WARM (120). Writes OUT_DIR/<name>.jpg.
set -uo pipefail
cd "$(dirname "$0")/.."
OUT=$(realpath -m "$1"); VIEWS=$2; shift 2; mkdir -p "$OUT"
declare -A F=([r0]=0 [r1]=200 [r2]=400 [r3]=600 [r4]=800 [r5]=900)
shots=$(for v in $VIEWS; do printf '%s,' "${F[$v]}"; done)
# The flags --stand turns on by itself, spelled out for a path.
STAND="--clouds-profile valley-view --taa on --near-shadows --sky-vis --aod 0.050 --response dorf --no-vignetting --wb scene"
tools/gpu-lock --shared timeout "${LIMIT:-600}" "$BIN" --headless --no-hud --path bench/paths/skyline.path.toml --planet wgs84 \
  --shots "${shots%,}" --shots-dir "$OUT/raw" --warm "${WARM:-120}" --size 1920x1080 --utc "${UTC:-2012-06-25T21:00}" \
  --clouds --trees --grass --shrubs --rock --forest --materials analytic $STAND "$@" > "$OUT/log.txt" 2>&1 || { echo "RENDER FAILED"; tail -5 "$OUT/log.txt" | cut -c1-300; }
! grep "wgpu error" "$OUT/log.txt" || exit 1
for v in $VIEWS; do
  p=$OUT/raw/shot-$(printf %05d "${F[$v]}").ppm
  [ -e "$p" ] && python3 -c "from PIL import Image; Image.open('$p').save('$OUT/$v.jpg', quality=93)" && rm "$p" && echo "ok $v"
done
