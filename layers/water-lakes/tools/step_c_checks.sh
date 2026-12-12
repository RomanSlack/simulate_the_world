#!/bin/bash
# water-lakes-0005 step C checks on the GPU machine (pod: tools/remote bash THIS):
# lod-pair eye and far sets (two exposures, quick size), the per-pixel fetch A/B east of
# Antelope Island (wind toward the east, 5 m/s, the short-fetch band off the island's
# east shore) and orbit_shots_check. Renders are scored on the pod; PPMs are deleted.
set -u
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/workspace/target/wt-lakes}
STW=$CARGO_TARGET_DIR/release/stw
nice -n 10 cargo build --release -p stw-app 2>&1 | grep -E "^error|Finished"
rm -rf out/lod-pair/eye_* out/lod-pair/far_* out/fetch-ab out/orbit-shots
for set in eye far; do
  python3 layers/water-lakes/tools/lod_pair.py render out/lod-pair $set --quick > /dev/null 2>&1
  python3 layers/water-lakes/tools/lod_pair.py score out/lod-pair $set | python3 -c "import json,sys; r=json.load(sys.stdin); print('$set', r['lakes.lod_radiance_delta'])"
done
python3 -c "
from PIL import Image
for n in ['eye_sun30_w10_tosun','eye_sun60_w10_right','far_sun60_w10_tosun']:
    a=Image.open(f'out/lod-pair/{n}_on/shot-00000.ppm'); b=Image.open(f'out/lod-pair/{n}_off/shot-00000.ppm')
    w,h=a.size; c=Image.new('RGB',(w,h*2)); c.paste(a,(0,0)); c.paste(b,(0,h)); c.save(f'out/lod-pair/{n}_ab.jpg',quality=85)
"
for arm in px median; do
  e=""; [ $arm = median ] && e="STW_LAKES_FETCH_PX=0"
  env $e STW_LAKES_WIND=5,0 tools/gpu-lock --shared timeout 280 nice -n 19 $STW --headless --no-hud --size 1280x720 --utc 2026-06-21T17:35 \
    --exif 8,0.0025,100 --wb d65 --fov 60 --eye 300 --stand 41.0,-112.21,90,-45 --warm 60 --shots 0 --shots-dir out/fetch-ab/$arm 2>&1 | grep -E "panick|ERROR" || true
done
python3 -c "
from PIL import Image
a=Image.open('out/fetch-ab/px/shot-00000.ppm'); b=Image.open('out/fetch-ab/median/shot-00000.ppm')
w,h=a.size; c=Image.new('RGB',(w,h*2)); c.paste(a,(0,0)); c.paste(b,(0,h)); c.resize((w*3//4,h*3//2)).save('out/fetch-ab/fetch_ab.jpg',quality=85)
"
tools/gpu-lock --shared timeout 400 nice -n 19 $STW --headless --shots 0,600,1200,1800,2400,3600 --warm 30 --size 960x540 --no-hud --shots-dir out/orbit-shots > /dev/null 2>&1
python3 layers/atmosphere/tools/orbit_shots_check.py out/orbit-shots 2>&1 | tail -3
find out/lod-pair out/fetch-ab out/orbit-shots -name "*.ppm" -delete
