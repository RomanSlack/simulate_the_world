#!/bin/bash
# Live-engine stills for trees-conifer-0015 (mountain forest from the valley).
# Run on the pod: tools/remote layers/trees-conifer/tools/forest_shots.sh OUT [EXTRA_FLAGS]
# TIMING=1: exclusive GPU lock (timing run) with nvidia-smi clock samples; WARM=frames.
# Views: owner (Valley View standpoint, heading 156) and vv014 (Mt Olympus west face,
# matched to the photo's date, time, framing and 55 mm DX lens: fov_y 16.2 deg, 1920x1285).
set -euo pipefail
OUT=${1:?out dir}
EXTRA=${2:-}
cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A8 || [ "${PIPESTATUS[0]}" = 0 ]
BIN=$CARGO_TARGET_DIR/release/stw
mkdir -p "$OUT"
LOCKARG=--shared
[ "${TIMING:-0}" = 1 ] && LOCKARG=
shot() { # name stand utc size fov extra
  mkdir -p "$OUT/$1"
  tools/gpu-lock $LOCKARG timeout 300 "$BIN" --headless --no-hud --materials analytic --trees \
    --stand "$2" --utc "$3" --size "$4" --fov "$5" --shots 0 --warm ${WARM:-64} --shots-dir "$OUT/$1" \
    --stats "$OUT/$1/stats.jsonl" $6 $EXTRA > "$OUT/$1/log.txt" 2>&1 || echo "$1 failed"
}
shot owner 40.701214,-111.858794,156,2 2012-06-25T21:00 1920x1080 40 --clouds
shot vv014 40.6646,-111.8356,100,9.9 2008-06-12T00:52 1920x1285 16.2 ""
