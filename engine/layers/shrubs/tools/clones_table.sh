#!/bin/bash
# Split table and tests only (no app), one build slot (ADR 0167). Pod, via tools/remote.
set -uo pipefail
touch layers/shrubs/src/*.rs layers/shrubs/shaders/*.slang layers/shrubs/examples/*.rs
/root/l2/l2slot env CARGO_BUILD_JOBS=3 bash -c 'cargo build --release -p stw-shrubs --example clone_split 2>&1 && cargo test --release -p stw-shrubs --lib --no-run 2>&1' > /tmp/clones_table.log || { grep -E "^(error|warning|l2slot)" -A9 /tmp/clones_table.log | head -90; exit 1; }
grep -E "^warning" -A6 /tmp/clones_table.log | head -20
export STW_CLONE_SPLIT=$PWD/layers/shrubs/src/clone_split.txt
time nice "$CARGO_TARGET_DIR/release/examples/clone_split" "$STW_CLONE_SPLIT"
awk 'NR%77==1' "$STW_CLONE_SPLIT"
test=$(grep -oE "\(.*deps/stw_shrubs-[0-9a-f]+\)" /tmp/clones_table.log | tail -1 | tr -d '()')
(cd layers/shrubs && STW_SKIP_GPU=1 nice "$test" --nocapture 2>&1 | tail -60)
