#!/bin/bash
# terrain-micro-0004 pod run (tools/remote layers/terrain-micro/tools/run0004.sh): build,
# timing of the grid traversal vs the fixed-step march (exclusive lock, clocks sampled
# every 100 ms), quick pop check and stills (shared lock).
set -u
cd "$(dirname "$0")/../../.."
touch layers/terrain-micro/shaders/*.slang
nice -n 19 env CARGO_BUILD_JOBS=8 cargo build --release -p stw-terrain-micro --bin terrain-micro-harness 2>&1 | tail -2
H=$CARGO_TARGET_DIR/release/terrain-micro-harness
O=out/terrain-micro-0004
mkdir -p $O
for mode in trace march; do
  tr=1; [ $mode = march ] && tr=0
  tools/gpu-lock timeout 290 bash -c "nvidia-smi --query-gpu=timestamp,pstate,clocks.gr,utilization.gpu --format=csv,noheader -lms 100 > $O/$mode-clocks.csv & S=\$!; STW_MICRO_TRACE=$tr $H timing --from 3400 --to 5300 --out $O --tag $mode --warm 40; kill \$S"
done
tools/gpu-lock --shared timeout 280 $H pop --from 3520 --to 3720 --step 90 --out $O --tag trace
tools/gpu-lock --shared timeout 200 $H stills --frames 4000,4700 --k 1 --out $O --tag trace
