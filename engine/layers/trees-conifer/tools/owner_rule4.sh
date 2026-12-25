#!/bin/bash
# Rule-4 check at the owner view (Valley View standpoint, heading 156, 2012-06-25 21:00Z):
# the same still with and without --forest at one fixed exposure (--exif, so auto exposure
# cannot hide or fake a change of the mean). Run on the pod:
#   tools/remote layers/trees-conifer/tools/owner_rule4.sh OUT [EXTRA_FLAGS]
set -euo pipefail
OUT=${1:?out dir}
EXTRA=${2:-}
cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A8 || [ "${PIPESTATUS[0]}" = 0 ]
BIN=$CARGO_TARGET_DIR/release/stw
for f in no-forest forest; do
  mkdir -p "$OUT/$f"
  tools/gpu-lock --shared timeout 300 "$BIN" --headless --no-hud --materials analytic --trees \
    --stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00 --size 1920x1080 --fov 40 --clouds \
    --exif 8,0.004,100 --shots 0 --warm 64 --shots-dir "$OUT/$f" --$f $EXTRA > "$OUT/$f/log.txt" 2>&1 || echo "$f failed"
done
