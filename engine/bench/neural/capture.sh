#!/bin/bash
# Training and held-out captures for ADR 0164 (bench/neural/recon.py reads them). On the pod:
#   STW_REMOTE_WT=/root/wt tools/remote bench/neural/capture.sh OUT_DIR [job ...]
# About 10 GB per job at 1080p: OUT_DIR on the pod's own disk, never in the worktree.
# Finished moves are skipped, so a rerun continues. Two renders at a time.
set -uo pipefail
OUT=$1; shift; mkdir -p "$OUT/log"
JOBS_WANTED=${*:-owner vv014 lowsun shore air creek steppe vv009 blanche}
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
J=2012-06-25T21:00
run() { # job, stand, poses, flags...
  local n=$1 st=$2 poses=$3; shift 3
  echo "$(date +%T) start $n"
  STW_NEURAL_CAPTURE="$OUT" tools/gpu-lock --shared timeout "${LIMIT:-600}" "$BIN" --headless --no-hud --taa on \
    --size 1920x1080 --warm "${WARM:-60}" --stand "$st" --poses "$poses" "$@" $FULL > "$OUT/log/$n.txt" 2>&1 \
    && echo "$(date +%T) ok $n" || echo "$(date +%T) FAIL $n: $(tail -2 "$OUT/log/$n.txt" | tr '\n' ' ' | cut -c1-300)"
}
job() {
  local P=40.701214,-111.858794
  case $1 in
    owner) run owner $P,156,2 "owner:$P,156,2:1.7:40;ownerground:$P,156,-35:1.7:40;valleytrees:$P,200,1:1.7:15;near1:40.7025,-111.8575,40,-8:1.7:50;near2:40.7001,-111.8620,290,-4:1.7:40;near3:40.7030,-111.8610,110,-20:3:55" --utc $J;;
    vv014) run vv014 40.684627,-111.79797,145.63,14.64 "vv014:40.684627,-111.79797,145.63,14.64:5:16.2" --utc 2008-06-12T00:52 --aod 0.07;;
    air) run air 40.6560,-111.7900,95,-8 "air:40.6560,-111.7900,95,-8:300:45;airlow:40.6575,-111.7930,60,-15:40:45" --utc 2012-06-26T00:30;;
    creek) run creek 40.622856,-111.755110,102,-14 "creek:40.622856,-111.755110,102,-14:1.7:55" --utc $J;;
    # held out: never trained on
    lowsun) run lowsun $P,120,4 "lowsun:$P,120,4:1.7:40;lowsundown:$P,75,-25:1.7:50" --utc 2012-06-26T01:45;;
    shore) run shore 40.60640,-111.69290,150,-9 "blancheshore:40.60640,-111.69290,150,-9:1.7:50" --utc $J;;
    steppe) run steppe 40.605266,-111.933075,69.551,-3 "steppe:40.605266,-111.933075,69.551,-3:1.7:40" --utc 2015-07-05T23:21:50;;
    vv009) run vv009 40.518969,-111.900714,60.395,-5.85 "vv009:40.518969,-111.900714,60.395,-5.85:1.7:24.184" --utc 2016-07-06T20:36:29 --aod 0.075;;
    blanche) run blanche 40.6560,-111.7710,148,-6 "blanche:40.6560,-111.7710,148,-6:500:40" --utc 2026-10-01T00:40;;
  esac
}
for j in $JOBS_WANTED; do
  while [ "$(jobs -rp | wc -l)" -ge "${PAR:-2}" ]; do wait -n; done
  job "$j" &
done
wait
