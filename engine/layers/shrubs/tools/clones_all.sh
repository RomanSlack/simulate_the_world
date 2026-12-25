#!/bin/bash
# One pod job: every compile in one build slot, then table, tests, stills (ADR 0167).
# tools/remote layers/shrubs/tools/clones_all.sh OUT "arms" "views"
set -uo pipefail
T=$CARGO_TARGET_DIR/release
touch layers/shrubs/src/*.rs layers/shrubs/shaders/*.slang layers/shrubs/examples/*.rs
/root/l2/l2slot env CARGO_BUILD_JOBS=4 bash -c 'cargo build --release -p stw-shrubs --example clone_split 2>&1 && cargo build --release -p stw-app 2>&1 && cargo test --release -p stw-shrubs --lib --no-run 2>&1' > /tmp/clones_build.log || { grep -E "^(error|warning|l2slot)" -A9 /tmp/clones_build.log | head -90; exit 1; }
grep -E "^warning" -A6 /tmp/clones_build.log | head -20
export STW_CLONE_SPLIT=$PWD/layers/shrubs/src/clone_split.txt
[ "${TABLE:-1}" = 1 ] && time nice "$T/examples/clone_split" "$STW_CLONE_SPLIT" && awk 'NR%77==1' "$STW_CLONE_SPLIT"
test=$(grep -oE "\(.*deps/stw_shrubs-[0-9a-f]+\)" /tmp/clones_build.log | tail -1 | tr -d '()')
(cd layers/shrubs && STW_SKIP_GPU=1 nice "$test" clones --nocapture 2>&1 | tail -40)
BUILD=0 layers/shrubs/tools/clones_ab.sh "$1" "$2" "$3"
