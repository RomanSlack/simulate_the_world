#!/bin/bash
# clouds-0015: live-engine stills of the cumulus deck seen from above at golden hour over the
# Wasatch (apps/stw --headless --stand). One process per view, each its own shared GPU lock hold.
#   [UTC=2012-06-26T02:15] [EYE=9000] [SIZE=1280x720] [SNAP=era5-2012-06-25T21-blcu] [STW=path] \
#     layers/clouds/tools/above/stills.sh OUT_DIR "name:lat,lon,heading,pitch:fov" ... [-- extra stw args]
set -euo pipefail
OUT=$1; shift
STW=${STW:-${CARGO_TARGET_DIR:-target}/release/stw}
mkdir -p "$OUT"
VIEWS=(); while [ $# -gt 0 ] && [ "$1" != -- ]; do VIEWS+=("$1"); shift; done
[ "${1:-}" = -- ] && shift
for v in "${VIEWS[@]}"; do
  IFS=: read -r name stand fov <<<"$v"
  d="$OUT/$name"; mkdir -p "$d"
  tools/gpu-lock --shared timeout -k 10 280 "$STW" --headless --stand "$stand" --eye "${EYE:-9000}" --fov "$fov" \
    --utc "${UTC:-2012-06-26T02:15}" --clouds --clouds-snapshot "${SNAP:-era5-2012-06-25T21-blcu}" --no-hud \
    --size "${SIZE:-1280x720}" --shots 40 --warm "${WARM:-64}" --shots-dir "$d" "$@" 2>&1 | grep -E "stand at|clouds|panic|error" | tail -4 || true
  for f in "$d"/shot-*.ppm; do python3 -I -c "
import sys
from PIL import Image
Image.open(sys.argv[1]).save(sys.argv[2], quality=92)" "$f" "$OUT/$name.jpg" && rm -f "$f"; done
done
ls -la "$OUT"
