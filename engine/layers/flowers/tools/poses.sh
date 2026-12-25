#!/bin/bash
# Pod only: try standpoints, poses.sh TAG MODE "name:flags" ... (one after the other, no deletes)
set -uo pipefail
TAG=$1; M=$2; shift 2; RAW=/root/fb2-raw/$TAG-$(date +%H%M%S); mkdir -p "$RAW" "out/$TAG"
for p in "$@"; do n=${p%%:*}; d=$RAW/$n; mkdir -p "$d"
  STW_COMMUNITIES=$M tools/gpu-lock --shared timeout 600 "$CARGO_TARGET_DIR/release/stw" --headless --no-hud --shots 0 --shots-dir "$d" --warm "${WARM:-120}" ${p#*:} --clouds --trees --grass --shrubs --rock --forest --materials analytic > "$d/log.txt" 2>&1 \
  && python3 -c "import sys; from PIL import Image; Image.open(sys.argv[1]).convert('RGB').save(sys.argv[2], quality=90)" "$d/shot-00000.ppm" "out/$TAG/$n-$M.jpg" && echo "ok $n $(grep -m1 'plants near' "$d/log.txt")" || { echo "FAIL $n"; tail -4 "$d/log.txt" | cut -c1-250; }
done
