#!/bin/bash
P=40.701214,-111.858794; F="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
S="--stand $P,200,1 --fov 15 --utc 2012-06-25T21:00"
B="lit=300,655,1000,668 dark=300,720,1600,800 farlit=1200,635,1600,645 blades=300,930,1600,1000 sky=900,5,1100,40"
r(){ n=$1; shift; bench/light_iso.sh out/iso $n STW_DUMP_LIGHT=8 "$@" && python3 bench/light_probe.py out/iso/raw/$n $B; rm -f out/iso/raw/$n/shot*; }
r base $S $F &
r nocloudsh STW_NO_CLOUD_SHADOW=1 $S $F & wait
r nograss $S --clouds --trees --shrubs --rock --forest --materials analytic &
r terrain $S --clouds & wait
r noskyvis $S $F --no-sky-vis &
r cloudterm $S $F --sun-vis-debug cloud & wait
r skyvis $S $F --sky-vis-debug
grep -h "stw:" out/iso/raw/base/log.txt | tail -5
