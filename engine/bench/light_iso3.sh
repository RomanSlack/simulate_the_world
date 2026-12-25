#!/bin/bash
cd "$(dirname "$0")/.."
cargo build --release -p stw-app 2>&1 | grep -E "^error|Finished" -A6
V=${V:-vv014}
A="$(python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$V'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))") --materials analytic --trees --forest --rock --shrubs"
B="sky=860,170,1050,200 bowl=1330,660,1370,720 bowl2=1300,690,1330,760 rockS=1240,540,1300,590 green=900,1160,1150,1240 shadeR=1700,900,1760,960"
r(){ n=$1; shift; bench/light_iso.sh out/iso3 $n STW_DUMP_LIGHT=4 "$@" $(echo "$A $X" | sed 's/--aod 0.07 \(.*--aod\)/\1/') && python3 bench/light_shade.py out/iso3/raw/$n; rm -f out/iso3/raw/$n/shot*; }
r base & X=--no-sky-bounce r nobounce & wait
r slope STW_SLOPE_SKY=1 & X=--no-sky-vis r noskyvis & wait
X='--aod 0.0' r aod0 & wait
