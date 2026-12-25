#!/bin/bash
# Density samples per march pixel and stills at fixed exposure, from engine/: count.sh BIN OUT "label:settings ..." "POSES"
# The counts need a build of commit 594c2c5b3 (it packs counters into clouds.march_aux and dumps them); later commits have none.
. bench/swarm_pose.sh
B=$1; O=$2; mkdir -p $O
one() { mkdir -p $O/$1; tools/gpu-lock --shared timeout 600 env STW_DUMP_CLOUD_AUX=1 STW_CLOUDS_SETTINGS=$3 $B --headless --no-hud --size 1920x1080 --shots 0 --shots-dir $O/$1 --warm ${WARM:-120} $(pose $2) $FULL --exif 8,0.0025,100 > $O/$1/log.txt 2>&1 || { echo FAIL $1; tail -3 $O/$1/log.txt; }; nice python3 layers/clouds/tools/cost/cnt.py $O/$1 $1; }
for p in $4; do for s in $3; do
  while [ $(jobs -rp | wc -l) -ge 2 ]; do wait -n; done; one $p-${s%%:*} $p ${s#*:} &
done; done; wait
