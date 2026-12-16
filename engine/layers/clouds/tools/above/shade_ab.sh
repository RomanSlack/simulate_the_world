#!/bin/bash
# clouds-0016: owner view with fixed exposure (--exif) and no look: cloud shadows off,
# shadows with the clear-sky fill (STW_NO_CLOUD_SKY), shadows with the cloudy sky (clouds.sky).
set -uo pipefail
O=/workspace/stw/out/c16; mkdir -p $O
nice -n 19 cargo build --release -q -p stw-app 2>&1 | tail -5
B=/workspace/target/wt-spvaudit/release/stw
EXIF=${EXIF:-16,0.008,100}
run() { # name utc
  rm -rf $O/$1
  tools/gpu-lock --shared timeout -k 10 200 $B --headless --stand 40.701214,-111.858794,156,2 --eye 1.7 --fov 40 --utc $2 \
   --clouds --clouds-snapshot era5-2012-06-25T21-blcu --no-hud --size 1920x1080 --shots 1 --warm ${WARM:-60} --exif $EXIF ${LOOK:---look off} --shots-dir $O/$1 --stats $O/$1/stats.jsonl > $O/$1.log 2>&1
  for f in $O/$1/shot-*.ppm; do python3 -I -c "import sys;from PIL import Image;Image.open(sys.argv[1]).save(sys.argv[2])" $f $O/$1.png && rm -f $f; done
  grep -i "panic\|wgpu error\|validation" $O/$1.log | head -3
  tail -1 $O/$1/stats.jsonl | python3 -c "import json,sys; r=json.loads(sys.stdin.read()); print('$1', 'e_sun_g', round(r['e_sun_g'],1), 'e_sky_g', round(r['e_sky_g'],2), 'ev100', round(r['ev100'],2))"
}
for T in ${TIMES:-2012-06-25T21:00}; do
  n=${T:11:2}${T:14:2}
  STW_NO_CLOUD_SHADOW=1 STW_NO_CLOUD_SKY=1 run soff_$n $T
  STW_NO_CLOUD_SKY=1 run sclear_$n $T
  run ssky_$n $T
done
