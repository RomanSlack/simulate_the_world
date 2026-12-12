#!/bin/bash
# clouds-0016: owner-view A/B stills (without / with cloud shadows, and the cloud term alone)
# at 15:00 MDT and golden hour. Live engine, 1920x1080.
set -uo pipefail
O=/workspace/stw/out/c16; mkdir -p $O
nice -n 19 cargo build --release -q -p stw-app 2>&1 | tail -5
B=/workspace/target/wt-spvaudit/release/stw
run() { # name utc extra
  rm -rf $O/$1
  tools/gpu-lock --shared timeout -k 10 200 $B --headless --stand 40.701214,-111.858794,156,2 --eye 1.7 --fov 40 --utc $2 \
   --clouds --clouds-snapshot era5-2012-06-25T21-blcu --no-hud --size 1920x1080 --shots 1 --warm 60 --shots-dir $O/$1 --stats $O/$1/stats.jsonl "${@:3}" > $O/$1.log 2>&1
  for f in $O/$1/shot-*.ppm; do python3 -I -c "import sys;from PIL import Image;Image.open(sys.argv[1]).save(sys.argv[2])" $f $O/$1.png && rm -f $f; done
  grep -i "panic\|wgpu error" $O/$1.log | head -3
}
for T in 2012-06-25T21:00 2012-06-26T02:15; do
  n=${T:11:2}${T:14:2}
  STW_NO_CLOUD_SHADOW=1 run off_$n $T
  run on_$n $T
  run term_$n $T --sun-vis-debug cloud
done
ls $O/*.png
