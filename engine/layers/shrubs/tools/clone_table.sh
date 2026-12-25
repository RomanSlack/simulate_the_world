#!/bin/bash
# Rebuild the clone canopy's split table and run its tests (pod, via tools/remote; ADR 0167).
set -uo pipefail
export CARGO_BUILD_JOBS=3
touch layers/shrubs/src/*.rs layers/shrubs/shaders/*.slang
/root/l2/l2slot cargo build --release -p stw-shrubs --example clone_split 2>&1 | grep -E "^(error|warning)|Finished" -A9 | head -80
BIN=$CARGO_TARGET_DIR/release/examples/clone_split
time nice "$BIN" layers/shrubs/src/clone_split.txt
awk 'NR%77==1' layers/shrubs/src/clone_split.txt
touch layers/shrubs/src/clones.rs
/root/l2/l2slot cargo test --release -p stw-shrubs --lib --no-run 2>&1 | grep -E "^(error|warning)|Finished" -A9 | head -60
STW_SKIP_GPU=1 cargo test --release -p stw-shrubs --lib clones -- --nocapture 2>&1 | grep -v "^ *Compiling" | tail -40
