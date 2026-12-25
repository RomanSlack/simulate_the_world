#!/bin/bash
cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning: unused)|Finished" -A6
P=40.701214,-111.858794; F="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
r(){ n=$1; b=$2; shift 2; bench/light_iso.sh out/iso $n STW_DUMP_LIGHT=8 "$@" && python3 bench/light_probe.py out/iso/raw/$n $b; rm -f out/iso/raw/$n/shot*; grep -h "stw: light\|ev100" out/iso/raw/$n/log.txt; }
VT="--stand $P,200,1 --fov 15 --utc 2012-06-25T21:00"; OW="--stand $P,156,2 --utc 2012-06-25T21:00"
BV="lit=300,655,1000,668 dark=300,720,1600,800 farlit=1200,635,1600,645 tree=780,640,830,665 trunkgnd=580,640,630,670 sky=900,5,1100,40"
BO="dark=600,600,1300,625 mid=600,680,1300,760 near=300,850,1500,1000 far=1000,570,1400,585 mtn=350,460,600,540 tree=845,560,875,585 sky=900,5,1100,40"
r vt "$BV" $VT $F & r vt_nc "$BV" STW_NO_CLOUD_SHADOW=1 $VT $F & wait
r ow "$BO" $OW $F & r ow_nc "$BO" STW_NO_CLOUD_SHADOW=1 $OW $F & wait
r ow_ng "$BO" $OW --clouds --trees --shrubs --rock --forest --materials analytic & r ow_ncs "$BO" STW_NO_CLOUD_SKY=1 $OW $F & wait
