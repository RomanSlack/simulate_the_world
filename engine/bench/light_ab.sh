#!/bin/bash
# usage: light_ab.sh TAG [views...]; builds, renders views, prints linear boxes. ENVs pass through.
cd "$(dirname "$0")/.."; T=$1; shift
touch layers/*/shaders/*.slang apps/stw/shaders/*.slang
cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning: unused)|Finished" -A9 | tail -30; [ ${PIPESTATUS[0]} = 0 ] || exit 1
P=40.701214,-111.858794; F="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
r(){ n=$1; b=$2; shift 2; bench/light_iso.sh out/$T $n STW_DUMP_LIGHT=8 "$@" && python3 bench/light_probe.py out/$T/raw/$n $b; rm -f out/$T/raw/$n/shot*; grep -h "stw: light" out/$T/raw/$n/log.txt; }
ph(){ python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$1'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))"; }
for v in "$@"; do case $v in
 vt) r vt "lit=300,655,1000,668 dark=300,720,1600,800 farlit=1200,635,1600,645 tree=780,640,830,665 sky=900,5,1100,40" --stand $P,200,1 --fov 15 --utc 2012-06-25T21:00 $F & ;;
 vt_nc) r vt_nc "lit=300,655,1000,668 dark=300,720,1600,800 farlit=1200,635,1600,645 tree=780,640,830,665 sky=900,5,1100,40" STW_NO_CLOUD_SHADOW=1 --stand $P,200,1 --fov 15 --utc 2012-06-25T21:00 $F & ;;
 ow) r ow "dark=600,600,1300,625 mid=600,680,1300,760 near=300,850,1500,1000 far=1000,570,1400,585 mtn=350,460,600,540 sky=900,5,1100,40" --stand $P,156,2 --utc 2012-06-25T21:00 $F & ;;
 ow_nc) r ow_nc "dark=600,600,1300,625 mid=600,680,1300,760 near=300,850,1500,1000 far=1000,570,1400,585 mtn=350,460,600,540 sky=900,5,1100,40" STW_NO_CLOUD_SHADOW=1 --stand $P,156,2 --utc 2012-06-25T21:00 $F & ;;
 low) r low "near=300,850,1500,1000 sky=900,5,1100,40" --stand $P,120,4 --utc 2012-06-26T01:45 $F & ;;
 vv*) r $v "sky=20,20,200,100" $(ph $v) --materials analytic --trees --forest --rock --shrubs & ;;
esac; while [ "$(jobs -rp | wc -l)" -ge 2 ]; do wait -n; done; done; wait
