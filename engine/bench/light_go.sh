#!/bin/bash
# TAG JOBFILE.. : copies the current build to /root/light-ab/new, runs each job file in its own hold (parallel), prints stats
cd "$(dirname "$0")/.."; T=out/$1; shift
mkdir -p /root/light-ab/new/release; cp "$CARGO_TARGET_DIR/release/stw" /root/light-ab/new/release/stw.tmp && mv /root/light-ab/new/release/stw.tmp /root/light-ab/new/release/stw
for j in "$@"; do bench/light_batch.sh $T $j & done; wait
python3 bench/light_stats.py $T
