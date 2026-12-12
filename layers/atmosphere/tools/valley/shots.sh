#!/bin/bash
# usage: shots.sh TAG [extra stw args...]  (run on the pod via tools/remote)
set -e
TAG=$1; shift
OUT=out/valley/$TAG
mkdir -p $OUT
nice -n 5 tools/gpu-lock --shared $CARGO_TARGET_DIR/release/stw --headless --path layers/atmosphere/tools/valley/valley-view-stand.path.toml \
  --utc 2012-06-25T21:00 --shots 100,400,700,1000,1300 --warm 90 --shots-dir $OUT --no-hud --stats $OUT/stats.jsonl "$@" 2>&1 | grep -v '^stw: placeholder' | tail -5
for f in $OUT/*.ppm; do python3 -c "
import sys
from PIL import Image
Image.open(sys.argv[1]).save(sys.argv[1][:-4]+'.png')" $f && rm $f; done
