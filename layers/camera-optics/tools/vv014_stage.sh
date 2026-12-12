#!/bin/bash
# vv014 aerial-perspective stage check (camera-optics-0004), on the pod:
#   tools/remote layers/camera-optics/tools/vv014_stage.sh OUT [extra stw args...]
# Renders the vv014 repro with trees-conifer debug mode 6 (only crown pixels keep their
# radiance; everything else is black before aerial perspective) and mode 0, with stats.
set -euo pipefail
OUT=${1:?out}; shift
cargo build --release -p stw-app 2>&1 | grep -E '^error|Finished' | head -3
BIN=$CARGO_TARGET_DIR/release/stw
mkdir -p "$OUT"
# stw rejects a repeated flag, so each default yields to a caller-given flag (as tools/valley-view-live).
given=" $* "
D=()
add() { case "$given" in *" $1 "*) ;; *) D+=("$@") ;; esac; }
add --forest; add --stand 40.656,-111.835,92,11; add --eye 10; add --fov 16.3; add --utc 2008-06-12T00:52; add --warm 64
for m in 6 0; do
  d=$OUT/m$m; mkdir -p $d
  STW_STAND_DEBUG=$m nice -n 5 tools/gpu-lock --shared timeout 300 $BIN --headless --no-hud "${D[@]}" \
    --shots 0 --shots-dir $d --stats $d/stats.jsonl "$@" > $d/log.txt 2>&1 || { echo "m$m failed"; tail -5 $d/log.txt; }
  python3 -c "import sys; from PIL import Image; Image.open(sys.argv[1]).save(sys.argv[2])" $d/shot-00000.ppm $OUT/m$m.png && rm $d/shot-00000.ppm
done
