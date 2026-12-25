#!/bin/bash
# Lighting cost (lane cost-lighting): shader versions of lighting.sun and lighting.local at one pose
# from one binary (STW_LIGHT_SPV). On the pod: bench/cost_lighting.sh OUT "pose|label|K=V;K2=V2 ..."
# Dumps the raw light of the last frame; bench/cost_lighting.py OUT compares and tabulates.
O=$1; mkdir -p "$O"; W=${WARM:-120}; P=40.701214,-111.858794
F="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
pose() {
  case $1 in
    owner-ground) echo "--stand $P,156,-35 --utc 2012-06-25T21:00";;
    owner-lowsun) echo "--stand $P,120,4 --utc 2012-06-26T01:45";;
    olympus-air) echo "--stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30";;
  esac
}
for r in $2; do
  IFS='|' read -r p l e <<< "$r"; d=$O/$p/$l; mkdir -p "$d"
  tools/gpu-lock --shared timeout 600 env STW_DUMP_LIGHT=1 ${e//;/ } "$CARGO_TARGET_DIR/release/stw" --headless --no-hud --size 1920x1080 \
    --shots 0 --shots-dir "$d" --warm "$W" --per-pass --stats "$d/stats.jsonl" $(pose "$p") $F > "$d/log.txt" 2>&1
  echo "$p $l rc $? $(date +%T)"
done
