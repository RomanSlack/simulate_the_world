#!/bin/bash
# lane gi-b2 (ADR 0171), on the pod: bench/bounce_set.sh OUT "names" [stw flags]. One engine start per
# view and setting: NAME-off.jpg (probes off) and NAME-on.jpg (STW_LAND_BOUNCE=1), one binary.
# Raw frames stay on the pod in /tmp/gi-b2-raw (nothing is deleted, nothing large is synced).
# ARMS="off on" picks the settings, WARM the frames.
cd "$(dirname "$0")/.."; OUT=$1; N=$2; shift 2; mkdir -p "$OUT"
F="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
photo() { python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$1'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))"; }
one() { n=$1; arm=$2; shift 2; r=/tmp/gi-b2-raw/$(basename "$OUT")-$$/$n-$arm; mkdir -p "$r"; b=0; [ "$arm" = on ] && b=1
  tools/gpu-lock --shared timeout 400 env STW_LAND_BOUNCE=$b "$CARGO_TARGET_DIR/release/stw" --headless --no-hud --shots 0 --shots-dir "$r" --per-pass --warm "${WARM:-120}" "$@" > "$r/log.txt" 2>&1 && ! grep -q "wgpu error" "$r/log.txt" || { echo "FAIL $n $arm"; tail -4 "$r/log.txt" | cut -c1-600; return; }
  python3 -c "from PIL import Image; Image.open('$r/shot-00000.ppm').save('$OUT/$n-$arm.jpg', quality=92)" && cp "$r/log.txt" "$OUT/$n-$arm.txt" && echo "ok $n $arm"; }
for n in $N; do for arm in ${ARMS:-off on}; do
  while [ "$(jobs -rp | wc -l)" -ge 2 ]; do sleep 1; done
  case $n in
    vv014|vv001|vv009) one $n $arm $(photo $n) --materials analytic --trees --forest --rock --shrubs "$@" & ;;
    trees) one trees $arm --stand 40.701214,-111.858794,200,1 --fov 15 --utc 2012-06-25T21:00 $F "$@" & ;;
    snow) one snow $arm --scene fresh-snow $F "$@" & ;;
    canyon) one canyon $arm --stand 40.6294,-111.7393,75,6 --eye 60 --fov 50 --utc 2012-06-25T21:00 $F "$@" & ;;
    canyon-low) one canyon-low $arm --stand 40.6294,-111.7393,250,4 --eye 60 --fov 50 --utc 2012-06-25T15:00 $F "$@" & ;;
    air) one air $arm --stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30 $F "$@" & ;;
    winter) one winter $arm --stand 40.6200,-111.7000,20,2 --eye 150 --fov 50 --utc 2012-01-23T19:00 $F --snow "$@" & ;;
  esac; done; done; wait
