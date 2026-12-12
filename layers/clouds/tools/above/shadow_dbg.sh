#!/bin/bash
# clouds-0016: the cloud term from 2.5 km above the owner view, looking straight down.
set -uo pipefail
O=/workspace/stw/out/c16; mkdir -p $O
B=/workspace/target/wt-spvaudit/release/stw
run() { # name utc extra
  tools/gpu-lock --shared timeout -k 10 200 $B --headless --stand 40.701214,-111.858794,156,${PITCH:--89} --eye ${EYE:-2500} --fov ${FOV:-90} --utc $2 \
   --clouds --clouds-snapshot era5-2012-06-25T21-blcu --clouds-profile valley-view --no-hud --size 1280x720 --shots 1 --warm 20 --shots-dir $O/$1 --stats $O/$1/stats.jsonl "${@:3}" > $O/$1.log 2>&1
  for f in $O/$1/shot-*.ppm; do python3 -I -c "import sys;from PIL import Image;Image.open(sys.argv[1]).save(sys.argv[2])" $f $O/$1.png && rm -f $f; done
  grep -i "panic\|error" $O/$1.log | head -3
}
run down21 2012-06-25T21:00 --sun-vis-debug cloud
run down21c 2012-06-25T21:00
