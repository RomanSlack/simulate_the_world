#!/bin/bash
# Herb-layer stills from the live engine (grass-0004, flowers-0002), owner profile
# (--clouds --trees --grass --materials analytic, as tools/valley-view-live), 2012-06-25
# 21:00 UTC unless UTC is set. Each view is its own short gpu-lock --shared hold.
# Usage: layers/grass/tools/herb_shots.sh OUT_DIR [extra stw args...]
# Views (VIEWS, default "stand feet a100 a1000"):
#   stand   the owner view: eye 1.7 m, heading 156, pitch 2
#   feet    eye 1.7 m, heading 156, pitch -60 (the ground at the walker's feet)
#   a100    eye 100 m, heading 156, pitch -20 (ground at about 300 m)
#   a1000   eye 1000 m, heading 156, pitch -25 (ground at about 2 km)
#   sNN     distance sweep: one ground point (40.70040 -111.85810, 95 m SSE of the stand)
#           seen at pitch -20 from NN metres along the owner's heading (camera moved back
#           and up), for the explicit-to-aggregate hand-off (60-90 m); fixed exposure
#           (--exif 8,0.0025,100) so views compare in radiance
# Writes OUT_DIR/<view>.png. Needs a release build of stw-app in $CARGO_TARGET_DIR.
set -euo pipefail
OUT=$1; shift
mkdir -p "$OUT"
BIN=${BIN:-${CARGO_TARGET_DIR:-target}/release/stw}
UTC=${UTC:-2012-06-25T21:00}
run() { # name lat,lon heading pitch eye [extra]
  local name=$1 ll=$2 hd=$3 pt=$4 eye=$5; shift 5
  local d="$OUT/$name.tmp"; rm -rf "$d"; mkdir -p "$d"
  tools/gpu-lock --shared timeout -k 10 600 "$BIN" --stand "$ll,$hd,$pt" --eye "$eye" --utc "$UTC" \
    --clouds --trees --grass --materials analytic \
    --headless --no-hud --shots 0 --warm "${WARM:-400}" --shots-dir "$d" --stats "$d/stats.jsonl" "$@" > "$d/log.txt" 2>&1 || { tail -20 "$d/log.txt"; return 1; }
  python3 -c "
import sys
from PIL import Image
Image.open(sys.argv[1]).save(sys.argv[2])" "$(ls "$d"/*.ppm | head -1)" "$OUT/$name.png"
  rm -f "$d"/*.ppm
  if grep -q "wgpu error" "$d/log.txt"; then grep -A4 "wgpu error" "$d/log.txt" | head -8; return 1; fi
}
LL=40.701214,-111.858794
sweep() { # NN: camera NN m back from the target along heading 156, eye NN * tan(20 deg)
  python3 - "$1" <<'PY'
import math, sys
d = float(sys.argv[1]); la, lo = 40.70040, -111.85810; hd = math.radians(156)
dn, de = -d * math.cos(hd), -d * math.sin(hd)
print(f"{la + dn / 111132.0:.6f},{lo + de / (111320.0 * math.cos(math.radians(la))):.6f} {d * math.tan(math.radians(20)):.2f}")
PY
}
for v in ${VIEWS:-stand feet a100 a1000}; do
  case $v in
    stand) run stand $LL 156 2 1.7 "$@" ;;
    feet) run feet $LL 156 -60 1.7 "$@" ;;
    a100) run a100 $LL 156 -20 100 "$@" ;;
    a1000) run a1000 $LL 156 -25 1000 "$@" ;;
    s*) read -r ll eye < <(sweep "${v#s}"); run "$v" "$ll" 156 -20 "$eye" --fov 20 --exif 8,0.0025,100 "$@" ;;
  esac
done
