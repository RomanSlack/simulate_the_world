#!/bin/bash
# ADR 0104: the western United States from 6,400 km straight down: level ground must carry no slope cover.
#   tools/remote bench/slope_orbit.sh OUT.jpg [stw binary]
set -uo pipefail
OUT=$(realpath -m "$1"); BIN=${2:-$CARGO_TARGET_DIR/release/stw}; R=$(mktemp -d)
tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$R" --warm 120 --size 1600x1000 \
  --stand 40.656,-111.79,0,-89.9 --eye 6400000 --fov 60 --utc 2012-06-25T19:30 --materials analytic > "$R/log.txt" 2>&1 || { echo "FAIL orbit"; tail -2 "$R/log.txt"; exit 1; }
python3 -c "from PIL import Image; Image.open('$R/shot-00000.ppm').save('$OUT', quality=92)" && echo "ok $(basename "$OUT")"
rm -rf "$R"
