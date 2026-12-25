#!/bin/bash
# lane gi: build, tests, then the pass on and off from the same binary, with indicative pass times.
cd "$(dirname "$0")/.."
export CARGO_BUILD_JOBS=4
cargo build --release -p stw-app 2>&1 | grep -E "^error|Finished|panicked" -A9 | tail -30
[ "${PIPESTATUS[0]}" = 0 ] || exit 1
( for c in stw-lighting-gi stw-grass stw-trees-broadleaf; do
    cargo test --release -p $c --no-run > /dev/null 2>&1
    # lighting-gi's older GPU tests ignore STW_SKIP_GPU, so hold the shared lock.
    STW_SKIP_GPU=1 tools/gpu-lock --shared cargo test --release -p $c 2>&1 | grep -E "^test result|FAILED|panicked|^error" -A5
    cargo clippy --release -p $c --all-targets -- -D warnings 2>&1 | grep -E "^error|Finished" -A9 | head -40
  done
  tools/gpu-lock --shared cargo test --release -p stw-lighting-gi --test local_gpu -- --nocapture 2>&1 | grep -E "gully|ball|test |panicked|error" ) > out/test.txt 2>&1 &
until [ "$(stat -c %s $STW_DATA/derived/terrain/v4/L23.pages)" -ge 5096920844 ]; do sleep 5; done
STW_LOCAL_LIGHT=1 bench/gi_set.sh "$1" "$2"
STW_LOCAL_LIGHT=0 bench/gi_set.sh "$1-off" "${3:-$2}"
wait; cat out/test.txt
