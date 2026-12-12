#!/bin/bash
# Valley View stills from the live engine (atmosphere-0013), on the pod via tools/remote:
#   layers/atmosphere/tools/valley/shots.sh TAG [extra stw args...]
# Owner's standpoint (main 900ad34) 40.701214 N 111.858794 W, eye 1.7 m, fov_y 40, 2012-06-25 21:00 UTC.
# Views (written as shot-00100..01300.png for sheet.py): owner view 156/+2, Twin Peaks 136/+3,
# south 187/0 (Point of the Mountain), Oquirrhs 248/+2 (towards the sun's azimuth), sun 234/+48.
set -e
TAG=$1; shift
OUT=out/valley/$TAG
mkdir -p $OUT
# stw rejects a repeated flag, so each default yields to a caller-given flag (as tools/valley-view-live).
given=" $* "
D=()
add() { case "$given" in *" $1 "*) ;; *) D+=("$@") ;; esac; }
add --utc 2012-06-25T21:00; add --warm 90
cargo build --release -p stw-app 2>&1 | grep -E '^error|Finished' | head -5
i=0
for v in 156,2 136,3 187,0 248,2 234,48; do
  f=$(( (i * 3 + 1) * 100 )); i=$((i + 1))
  d=$OUT/v$f; mkdir -p $d
  nice -n 5 tools/gpu-lock --shared $CARGO_TARGET_DIR/release/stw --headless --stand 40.701214,-111.858794,$v \
    "${D[@]}" --shots 0 --shots-dir $d --no-hud --stats $d/stats.jsonl "$@" > $d/log.txt 2>&1
  python3 -c "
import sys
from PIL import Image
Image.open(sys.argv[1]).save(sys.argv[2])" $d/shot-00000.ppm $OUT/shot-$(printf %05d $f).png
  rm -f $d/shot-00000.ppm
done
ls $OUT
