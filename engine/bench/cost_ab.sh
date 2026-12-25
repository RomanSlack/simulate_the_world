#!/bin/bash
# On the pod, after the crate's tests are built: light-ab at four views and all shader versions, then the table.
# bench/cost_ab.sh OUT
O=$1; mkdir -p $O; B=$CARGO_TARGET_DIR/release/examples/light-ab; P=40.701214,-111.858794; export RAYON_NUM_THREADS=8 STW_HZ_HALF=0
until [ -x $B ] || [ "$(date -u +%H%M)" -ge 0830 ]; do sleep 20; done
run() { # view label env args
  v=$1; l=$2; e=$3; shift 3; mkdir -p $O/$v/$l
  tools/gpu-lock --shared timeout 300 env ${e//;/ } $B $O/$v/$l "$@" > $O/$v/$l/log.txt 2>&1; echo "$v $l rc $? $(tail -1 $O/$v/$l/log.txt | cut -c1-200)"
}
set_() { v=$1; shift; for l in base base2 new cntbase cntnew; do run $v $l "STW_LIGHT_SPV=out/spv/${l%2}" "$@"; done; }
set_ ground $P 156,-35 1.7 55 230,64 1
set_ lowsun $P 120,4 1.7 55 286,12 1
set_ air 40.6560,-111.7900 95,-8 300 45 275,26 0
set_ air-low 40.6560,-111.7900 95,-8 300 45 292,5 0
run turn base "STW_HZ_HALF=0;STW_LIGHT_SPV=out/spv/new" 40.6560,-111.7900 95,-8 300 45 292,5 0 1
run turn half "STW_HZ_HALF=1;STW_LIGHT_SPV=out/spv/new" 40.6560,-111.7900 95,-8 300 45 292,5 0 1
nice python3 bench/cost_lighting.py $O
