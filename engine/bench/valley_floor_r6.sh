#!/bin/bash
# Round 6, on the pod, after round 5: the march of the same code, then the crate tests and clippy of the final state.
until ! pgrep -f "valley_floor_(pair|walk).sh r5" > /dev/null; do sleep 3; done
MODES=1 bench/valley_floor_pair.sh r5 vv009 vv001 lowsun owner &
export STW_SKIP_GPU=1 CARGO_BUILD_JOBS=4
/root/l2/l2slot cargo clippy -p stw-materials -p stw-app --all-targets -- -D warnings 2>&1 | grep -E "^(error|warning)|-->|Finished" | head -40
/root/l2/l2slot cargo test -p stw-materials --lib 2>&1 | grep -E "^error|test result|FAILED|panicked" -A3 | head -40
wait
