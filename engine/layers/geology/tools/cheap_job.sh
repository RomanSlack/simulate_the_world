#!/bin/bash
# Pod: CPU proof, build, picture pairs and timings (cheap_pairs.sh), then crate tests and clippy.
# Raw files stay in $1, outside the worktree. Usage: cheap_job.sh OUT "air mid near vv014 snow"
set -uo pipefail
O=$1; mkdir -p "$O"
python3 layers/geology/tools/cheap_check.py > "$O/check.txt" 2>&1; echo "cheap_check rc=$?"; tail -12 "$O/check.txt"
find layers/geology layers/materials apps/stw \( -name '*.rs' -o -name '*.slang' \) -exec touch {} +
/root/l2/l2slot env CARGO_BUILD_JOBS=3 cargo build --release -p stw-app > "$O/build.txt" 2>&1 || { tail -30 "$O/build.txt"; exit 1; }
echo "built $(date)"
layers/geology/tools/cheap_pairs.sh "$O" "$2"
/root/l2/l2slot env CARGO_BUILD_JOBS=3 STW_SKIP_GPU=1 cargo test --release -p stw-geology -p stw-materials > "$O/test.txt" 2>&1
echo "tests rc=$?"; grep -E '^(test result|error)|FAILED' "$O/test.txt"
/root/l2/l2slot env CARGO_BUILD_JOBS=3 cargo clippy -p stw-geology -p stw-materials -p stw-app -- -D warnings > "$O/clippy.txt" 2>&1
echo "clippy rc=$?"; grep -A8 '^error' "$O/clippy.txt" | head -30
date
