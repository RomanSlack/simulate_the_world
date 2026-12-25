#!/bin/bash
# lane gi: build, tests, then the pass on and off from the same binary, with indicative pass times.
cd "$(dirname "$0")/.."
export CARGO_BUILD_JOBS=4
cargo build --release -p stw-app 2>&1 | grep -E "^error|Finished|panicked" -A9 | tail -30
[ "${PIPESTATUS[0]}" = 0 ] || exit 1
( cargo test --release -p stw-lighting-gi --test local_gpu --no-run 2>&1 | tail -2
  tools/gpu-lock --shared cargo test --release -p stw-lighting-gi --test local_gpu -- --nocapture 2>&1 | grep -E "gully|ball|test |panicked|error" ) > out/test.txt 2>&1 &
bench/gi_set.sh "$1" "$2"
STW_LOCAL_LIGHT=0 bench/gi_set.sh "$1-off" "${3:-$2}"
wait; cat out/test.txt
