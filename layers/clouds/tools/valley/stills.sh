#!/bin/bash
# clouds-0012: live-engine stills at the Valley View standpoint (apps/stw headless, --shots).
#   [VV_PATH=judge] [WARM=N] [PROFILE= (empty: app default clouds settings)] [STW_CLOUDS_SETTINGS=...] layers/clouds/tools/valley/stills.sh OUT_DIR [extra stw args...]
# Views (valley-view-stills.path.toml): 50 main (heading 156, pitch 2), 150 main +30 deg, 250 sunward, 350 Twin Peaks.
set -euo pipefail
OUT=$1; shift
T=${CARGO_TARGET_DIR:-target}/release/stw
mkdir -p "$OUT"
P=${VV_PATH:-stills}
SHOTS=50,150,250,350
[ "$P" = judge ] && SHOTS=$(seq -s, 50 100 1550)
tools/gpu-lock ${LOCK:---shared} "$T" --headless --path layers/clouds/tools/valley/valley-view-$P.path.toml \
  --utc 2012-06-25T21:00 --clouds --clouds-snapshot ${SNAP:-era5-2012-06-25T21} ${PROFILE---clouds-profile valley-view --aod 0.05 --response dorf --no-vignetting --wb scene} --no-hud \
  --shots $SHOTS --warm "${WARM:-96}" --shots-dir "$OUT" "$@" 2>&1 | grep -E "clouds|error|panic|shot" | tail -8
for f in "$OUT"/shot-*.ppm; do python3 -I -c "
import sys
from PIL import Image
Image.open(sys.argv[1]).save(sys.argv[1][:-4] + '.png')" "$f" 2>/dev/null || convert "$f" "${f%.ppm}.png"; done
ls "$OUT"
