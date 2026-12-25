#!/bin/bash
# Compile inside one build slot, then run the CPU and llvmpipe tests of the table rebuilds outside it.
export CARGO_BUILD_JOBS=3
/root/l2/l2slot bash -c 'cargo test --release --no-run -p stw-atmosphere -p stw-weather; cargo check -p stw-app' 2>&1 | grep -E "^(error|warning)|-->|Finished|slot"
cargo test --release -p stw-atmosphere --lib -- --nocapture --test-threads=1 2>&1 | grep -v Compiling | tail -45
cargo test --release -p stw-weather --lib 2>&1 | grep "test "
STW_SOFTWARE=1 timeout 400 cargo test --release -p stw-atmosphere --test gpu -- spread_rebuild multiscatter --nocapture 2>&1 | tail -20
cargo test --release -p stw-atmosphere --test cpu 2>&1 | grep "test "
