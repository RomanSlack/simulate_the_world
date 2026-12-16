#!/bin/bash
# time-slider-0001: Dive recordings and stills on the pod (live engine, apps/stw headless).
#   tools/remote layers/time-slider/tools/audit_dive.sh OUT NAME [stw args...]
# NAME.mp4 (640x360, crf 12) of the whole default Dive path, plus NAME.log. One shared
# gpu-lock hold per call.
set -euo pipefail
OUT=${1:?out}; NAME=${2:?name}; shift 2
mkdir -p "$OUT"
BIN=$CARGO_TARGET_DIR/release/stw
t0=$(date +%s)
STW_CLOUD_STATS=1 STW_RECORD_CRF=12 tools/gpu-lock --shared timeout -k 10 600 "$BIN" --headless --no-hud --size 640x360 --record "$OUT/$NAME.mp4" "$@" > "$OUT/$NAME.log" 2>&1 || { echo "$NAME failed"; tail -5 "$OUT/$NAME.log"; }
echo "$NAME $(( $(date +%s) - t0 )) s"; grep -E "frame [0-9]+00 path|snapshot|clouds|celestial|stars" "$OUT/$NAME.log" | tail -4
