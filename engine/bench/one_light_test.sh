#!/bin/bash
# Tests and clippy for the crates lane one-light touches (on the pod).
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-4}
P="-p stw-app -p stw-lighting-gi -p stw-shrubs -p stw-trees-conifer-stand -p stw-water-lakes -p stw-water-rivers"
cargo test --release --no-run $P 2>&1 | grep -E "^error" -A12 | head -60
STW_SKIP_GPU=1 cargo test --release --lib $P 2>&1 | grep -E "^test result|FAILED|failed|panicked"
tools/gpu-lock --shared cargo test --release -p stw-lighting-gi --test sun_gpu 2>&1 | grep -E "^test |panicked" -A1
tools/gpu-lock --shared cargo test --release -p stw-app --test terrain_shade 2>&1 | grep -E "^test |panicked" -A1
cargo clippy --release --no-deps --all-targets $P -- -D warnings 2>&1 | grep -E "^(error|warning)" -A8 | head -50; echo tests done
