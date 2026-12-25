#!/bin/bash
# lighting-gi-0016 A/B: /root/light-ab/stw-base (pre-merge binary) against the current build.
# Shadow fill-in and final amount at the owner pose and vv014. TAG [views]
set -uo pipefail
cd "$(dirname "$0")/.."
export WARM=${WARM:-440}; O=out/$1; shift
P=40.701214,-111.858794,156,2; C="--trees --forest --rock --materials analytic"
VV="$(python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['vv014'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))")"
mkdir -p /root/light-ab/new/release /root/light-ab/base/release
cp "$CARGO_TARGET_DIR/release/stw" /root/light-ab/new/release/stw
one(){ # side name flags
  s=$1; n=$2; shift 2
  CARGO_TARGET_DIR=/root/light-ab/$s bench/light_iso.sh $O $n-$s STW_DUMP_LIGHT=2 STW_DUMP_EVERY=20 ${EV:-STW_NOOP=1} "$@" --stats $O/raw/$n-$s.json || return
  R=$O/raw/$n-$s; echo "$n $s $(python3 -I layers/lighting-gi/tools/shadow_converge.py $R)"; [ $n = vv ] && python3 bench/light_shade.py $R
  rm -f $R/shot-00000.sunvis.w* ; [ "${KEEP:-0}" = 1 ] || rm -f $R/shot*; }
for s in ${SIDES:-base new}; do
  one $s vv $C $VV
  one $s o2030 $C --stand $P --utc 2012-06-26T02:30
  one $s o1945 $C --stand $P --utc 2012-06-26T01:45
done
