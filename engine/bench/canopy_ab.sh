#!/bin/bash
# TEMP. canopy_ab.sh OUT VIEW...: GPU time of grass.canopy per saving (one entry per frame in turn), and stills.
set -uo pipefail
OUT=$1; shift; mkdir -p "$OUT"
BIN=$CARGO_TARGET_DIR/release/stw
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
P=40.701214,-111.858794
pose() { case $1 in
  owner) echo "--stand $P,156,2 --utc 2012-06-25T21:00";;
  owner-ground) echo "--stand $P,156,-35 --utc 2012-06-25T21:00";;
  vv*) python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$1'];p=v['pose']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))";;
esac; }
run() { # name cut warm extra...
  local d=$OUT/$1 c=$2 w=$3; shift 3; mkdir -p "$d"
  STW_CANOPY_CUT=$c tools/gpu-lock --shared timeout 400 "$BIN" --headless --no-hud --size 1920x1080 --shots 0 --shots-dir "$d" --warm "$w" "$@" $FULL > "$d/log.txt" 2>&1 || { echo "FAIL $d"; tail -3 "$d/log.txt" | cut -c1-300; }
}
export -f run pose; export OUT BIN FULL P
for v in "$@"; do
  p=$(pose "$v")
  run "$v-time" "${CYCLE:-0,256,1,2,4,8,16,32,64,128,512,767}" 1100 --per-pass --stats "$OUT/$v-time.jsonl" $p
  run "$v-a" 0 120 $p; run "$v-b" 0 120 $p; run "$v-new" 767 120 $p
  run "$v-blades" 767 60 --sun-vis-debug combined $p; run "$v-trees" 767 60 --sky-vis-debug $p
done
python3 bench/canopy_ab.py "$OUT" "$@"
