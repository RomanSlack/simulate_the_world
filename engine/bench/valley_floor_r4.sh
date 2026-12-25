#!/bin/bash
# Round 4: build once, both modes at the review poses, the walk, then the crate tests and clippy.
bench/valley_floor_go.sh "${1:-r4b}" vv009 vv001 owner lowsun air olympus-air
bench/valley_floor_walk.sh "${1:-r4b}"
export STW_SKIP_GPU=1 CARGO_BUILD_JOBS=4
/root/l2/l2slot cargo test -p stw-materials -p stw-app 2>&1 | grep -E "^error|test result|FAILED|panicked|failed" -A3 | head -40
/root/l2/l2slot cargo clippy -p stw-materials -p stw-app --all-targets -- -D warnings 2>&1 | grep -E "^(error|warning)|-->|Finished" | head -40
