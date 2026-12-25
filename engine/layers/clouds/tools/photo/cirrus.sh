#!/bin/bash
# Regenerate the test kernel, fit table, crate tests (on the pod).
export CARGO_BUILD_JOBS=3
bash layers/clouds/gen-shaders.sh | tail -1
cargo run --release -p stw-clouds --example cirrus_probe 2>&1 | grep -E "^cover|^error" -A5
STW_SKIP_GPU=1 cargo test --release -p stw-clouds --no-fail-fast 2>&1 | grep -E "^error|panicked|FAILED|test result|ice path|optical depth"
