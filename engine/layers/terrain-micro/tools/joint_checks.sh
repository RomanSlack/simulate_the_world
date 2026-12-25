#!/bin/bash
# Pod: the shared joint network's checks, one line each (geology blocks.rs, terrain-micro cliff.rs).
export STW_SKIP_GPU=1 CARGO_BUILD_JOBS=${JOBS:-12}
timeout 300 cargo test -p stw-geology --lib -- --nocapture blocks:: 2>&1 | grep -E "points:|test result|panicked|error" -A3
timeout 300 cargo test -p stw-terrain-micro --lib cliff:: -- --nocapture 2>&1 | grep -E "cover|blocks|test result|panicked|error" -A3
timeout 300 cargo test --release -p stw-terrain-micro --test joint_union -- --nocapture 2>&1 | grep -E "edges|test result|panicked|error" -A3
