#!/bin/bash
# clouds-0012: live-engine stills at the Valley View standpoint (apps/stw headless, --shots).
#   layers/clouds/tools/valley/stills.sh OUT_DIR [extra stw args...]
# Views (valley-view-stills.path.toml): 50 main (heading 156, pitch 2), 150 main +30 deg, 250 sunward, 350 Twin Peaks.
set -euo pipefail
OUT=$1; shift
T=${CARGO_TARGET_DIR:-target}/release/stw
mkdir -p "$OUT"
tools/gpu-lock --shared "$T" --headless --path layers/clouds/tools/valley/valley-view-stills.path.toml \
  --utc 2012-06-25T21:00 --clouds --clouds-snapshot era5-2012-06-25T21 --no-hud \
  --shots 50,150,250,350 --warm "${WARM:-96}" --shots-dir "$OUT" "$@" 2>&1 | grep -E "clouds|error|panic|shot" | tail -8
for f in "$OUT"/shot-*.ppm; do python3 -I -c "
import sys
from PIL import Image
Image.open(sys.argv[1]).save(sys.argv[1][:-4] + '.png')" "$f" 2>/dev/null || convert "$f" "${f%.ppm}.png"; done
ls "$OUT"
