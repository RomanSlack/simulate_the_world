#!/bin/bash
# Valley View grass stills from the live engine (apps/stw), each view its own short
# gpu-lock --shared hold. Usage: layers/grass/tools/shots.sh OUT_DIR [extra stw args...]
# Views (owner standpoint 40.701214 -111.858794, 2012-06-25 21:00 UTC):
#   feet    eye 1.7 m, heading 156, pitch -60 (the ground at the walker's feet)
#   mid     eye 1.7 m, heading 156, pitch -15 (tussocks at 3 to 15 m)
#   stand   eye 1.7 m, heading 156, pitch 2 (the owner's view)
#   south   eye 1.7 m, heading 180, pitch -1 (down the valley)
#   m100    eye 100 m, heading 156, pitch -12 (the 100 m view)
#   w1..w4  eye 1.7 m, headings 100 215 265 320, pitch -2 (extra standing views for the judge set)
#   full    the stand view with the owner's full profile (--clouds --trees --materials
#           analytic): regression still for ground detail leaking onto grass (v9 on main)
# Writes OUT_DIR/<view>.png. Needs a release build of stw-app in $CARGO_TARGET_DIR.
set -euo pipefail
OUT=$1; shift
mkdir -p "$OUT"
BIN=${CARGO_TARGET_DIR:-target}/release/stw
LL=40.701214,-111.858794
run() { # name heading pitch eye [extra stw args]
  local name=$1 hd=$2 pt=$3 eye=$4; shift 4
  local d="$OUT/$name.tmp"; rm -rf "$d"; mkdir -p "$d"
  tools/gpu-lock --shared "$BIN" --stand "$LL,$hd,$pt" --eye "$eye" --utc 2012-06-25T21:00 \
    --headless --no-hud --shots 0 --warm 48 --shots-dir "$d" --stats "$d/stats.jsonl" "$@" > "$d/log.txt" 2>&1 || { tail -20 "$d/log.txt"; return 1; }
  python3 -c "
import sys
from PIL import Image
Image.open(sys.argv[1]).save(sys.argv[2])" "$(ls "$d"/*.ppm | head -1)" "$OUT/$name.png"
  if grep -q "wgpu error" "$d/log.txt"; then grep -A4 "wgpu error" "$d/log.txt" | head -8; return 1; fi
}
for v in ${VIEWS:-feet stand south m100}; do
  case $v in
    feet) run feet 156 -60 1.7 "$@" ;;
    mid) run mid 156 -15 1.7 "$@" ;;
    stand) run stand 156 2 1.7 "$@" ;;
    south) run south 180 -1 1.7 "$@" ;;
    m100) run m100 156 -12 100 "$@" ;;
    w1) run w1 100 -2 1.7 "$@" ;;
    w2) run w2 215 -2 1.7 "$@" ;;
    w3) run w3 265 -2 1.7 "$@" ;;
    w4) run w4 320 -2 1.7 "$@" ;;
    full) run full 156 2 1.7 "$@" --clouds --trees --materials analytic ;;
  esac
done
