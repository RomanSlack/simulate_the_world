#!/bin/bash
# One call on the pod: lake crate tests and clippy, stw and the app's stone test, then the lake pairs.
set -uo pipefail
slot() { for _ in 1 2 3; do /root/l2/l2slot "$@"; r=$?; [ $r = 75 ] || return $r; done; return 75; }
touch apps/stw/src/*.rs layers/water-lakes/shaders/*.slang layers/water-lakes/src/*.rs layers/water-rivers/src/*.rs layers/water-rivers/shaders/*.slang
slot env CARGO_BUILD_JOBS=3 bash -c 'cargo test -p stw-water-lakes --no-run && cargo clippy -p stw-water-lakes --all-targets -- -D warnings' 2>&1 | grep -vE "Compiling|Checking|Download" | tail -40
[ "${PIPESTATUS[0]}" = 0 ] || { echo "LAKES BUILD FAILED"; exit 1; }
STW_SKIP_GPU=1 nice cargo test -p stw-water-lakes -- --nocapture 2>&1 | grep -E "test |panicked|hold no lake|result: .* [1-9][0-9]* passed"
slot env CARGO_BUILD_JOBS=3 bash -c 'cargo build --release -p stw-app && cargo test --release -p stw-app --no-run' 2>&1 | grep -vE "Compiling|Download" | tail -30
[ "${PIPESTATUS[0]}" = 0 ] || { echo "APP BUILD FAILED"; exit 1; }
date
STW_SKIP_GPU=1 nice cargo test --release -p stw-app blocks -- --nocapture --test-threads 1 2>&1 | grep -E "stones|flow map|test |panicked|result: .* [1-9][0-9]* passed"
bench/water_lean.sh "$@"
