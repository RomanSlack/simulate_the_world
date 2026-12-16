#!/bin/bash
# exclusive timing run at the gsl_wade view, 1920x1080, nvidia-smi sampled
set -u
STW=$CARGO_TARGET_DIR/release/stw
mkdir -p out/waves_timing
for ab in on off; do
  env_="" ; [ $ab = off ] && env_="STW_LAKES_WAVES=0"
  tools/gpu-lock bash -c "nvidia-smi --query-gpu=clocks.sm,pstate --format=csv,noheader -lms 100 > out/waves_timing/smi_$ab.csv & S=\$!; env $env_ timeout 240 nice -n 0 $STW --headless --no-hud --size 1920x1080 --utc 2026-06-21T19:00 --eye 3 --stand 40.95,-112.35,150,-5 --warm 60 --shots 900 --shots-dir out/waves_timing/shot_$ab --stats out/waves_timing/stats_$ab.jsonl 2>&1 | grep -E 'waves for|panick'; kill \$S"
done
