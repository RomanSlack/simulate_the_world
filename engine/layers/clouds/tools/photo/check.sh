#!/bin/bash
# Crate tests, clippy, CPU to GPU parity, then the full-scene review views (on the pod).
set -uo pipefail
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-6}
STW_SKIP_GPU=1 cargo test --release -p stw-clouds 2>&1 | grep -E "^error|panicked|FAILED|test result|cover 0|outside the coarse"
cargo clippy --release -p stw-clouds --all-targets -- -D warnings 2>&1 | grep -E "^(error|warning)|Finished" | head
cargo test --release --no-run -p stw-clouds --test gpu_density 2>&1 | tail -1
STW_PARITY_N=60000 tools/gpu-lock --shared timeout 200 cargo test --release -p stw-clouds --test gpu_density -- --nocapture 2>&1 | grep -E "max|test " | cut -c1-240
touch layers/clouds/shaders/*.slang
cargo build --release -p stw-app 2>&1 | grep -E "^error|Finished" ; [ "${PIPESTATUS[0]}" = 0 ] || exit 1
JOBS=4 STW_GPU_SLOTS=12 layers/clouds/tools/photo/full.sh "$@"
