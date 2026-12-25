#!/bin/bash
# On the pod: builds the conifer stand's tests in a slot, runs them, then the agreement table.
set -uo pipefail
mkdir -p out
export STW_SKIP_GPU=1
/root/l2/l2slot env CARGO_BUILD_JOBS=4 cargo test --release -p stw-trees-conifer-stand --no-run 2>&1 | tail -25
B=$(ls -t "$CARGO_TARGET_DIR"/release/deps/stw_trees_conifer_stand-* | grep -v '\.' | head -1)
echo "binary $B"
timeout 200 nice -n 10 "$B" agree --nocapture 2>&1 | tail -45
timeout 600 nice -n 10 cargo test --release -p stw-trees-conifer-stand 2>&1 | grep -E "^test |test result|panicked" | tail -60
