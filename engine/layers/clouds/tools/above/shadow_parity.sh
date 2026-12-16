#!/bin/bash
# clouds-0016: clouds_bench shadow (published map vs CPU) at 15:00 MDT and golden hour.
set -uo pipefail
nice -n 19 cargo build --release -q -p stw-clouds --example clouds_bench 2>&1 | tail -5
B=/workspace/target/wt-spvaudit/release/examples/clouds_bench
for H in ${HOURS:-21 26.25}; do
  [ -n "${ONE:-}" ] && [ "$H" != "21" ] && continue
  tools/gpu-lock --shared timeout -k 10 280 $B shadow --utc-hour $H --n ${N:-400} --snapshot /workspace/stw/derived/clouds/snapshots/era5-2012-06-25T21-blcu.stwc 2>&1 | tee /workspace/stw/out/c16/parity_$H.log | grep -v "^\s*$" | grep -v "^    \"\|^      " | tail -60
done
