#!/bin/bash
# clouds-0012: Valley View stills at a fixed exposure (f/11 1/250 ISO 100) with --stats, for dull.py and
# stepbias.py.  [STW_CLOUDS_SETTINGS=...] fixed_exposure_stills.sh OUT_DIR
OUT=$1
T=$CARGO_TARGET_DIR/release/stw
mkdir -p $OUT
tools/gpu-lock --shared $T --headless --path layers/clouds/tools/valley/valley-view-stills.path.toml --utc 2012-06-25T21:00 --clouds --clouds-snapshot era5-2012-06-25T21-blcu --clouds-profile valley-view --aod 0.05 --response dorf --no-vignetting --exif 11,0.004,100 --no-hud --shots 50,150,250,350 --warm 96 --shots-dir $OUT --stats $OUT/stats.jsonl 2>&1 | grep -E "panic|error"
for f in $OUT/shot-*.ppm; do python3 -I -c "
import sys
from PIL import Image
Image.open(sys.argv[1]).save(sys.argv[1][:-4]+'.png')" $f; done
