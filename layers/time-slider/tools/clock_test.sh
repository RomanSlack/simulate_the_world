#!/bin/bash
# time-slider-0002 checks on the pod: unit tests, clippy, a --date/--at still, a --scene
# still, and the key script through the live path (recorded). Run through tools/remote.
set -uo pipefail
OUT=${1:-out/ts2}; mkdir -p $OUT
CARGO_BUILD_JOBS=32 nice -n 10 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A7
CARGO_BUILD_JOBS=32 nice -n 10 cargo test --release -p stw-app --lib 2>&1 | grep -E "test result|FAILED|panicked" 
CARGO_BUILD_JOBS=32 nice -n 10 cargo clippy --release -p stw-app --all-targets -- -D warnings 2>&1 | grep -E "^(error|warning)" -A7 | head -40
BIN=$CARGO_TARGET_DIR/release/stw
P=(--clouds --trees --grass --materials analytic --stand 40.701214,-111.858794,156,2)
tools/gpu-lock --shared timeout -k 10 300 $BIN --headless "${P[@]}" --date 2012-06-25 --at civil --size 960x540 --shots 0 --warm 400 --shots-dir $OUT/at_civil > $OUT/at_civil.log 2>&1 || echo "at civil failed"
grep -E "shot 0|panick" $OUT/at_civil.log
tools/gpu-lock --shared timeout -k 10 300 $BIN --headless --scene valley-sunset --clouds --trees --grass --materials analytic --size 960x540 --shots 0 --warm 400 --shots-dir $OUT/scene > $OUT/scene.log 2>&1 || echo "scene failed"
grep -E "scene|shot 0|panick" $OUT/scene.log
tools/gpu-lock --shared timeout -k 10 300 $BIN --headless "${P[@]}" --utc 2012-06-25T19:00 --size 960x540 --input-script layers/time-slider/tools/clock_keys.script --record $OUT/keys.mp4 --record-width 640 --stats $OUT/keys.jsonl > $OUT/keys.log 2>&1 || echo "keys failed"
grep -E "season|panick|error" $OUT/keys.log
