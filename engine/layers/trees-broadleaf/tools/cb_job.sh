#!/bin/bash
# Temporary: tests, app build (one slot), then the pictures.
touch layers/trees-broadleaf/shaders/*.slang layers/trees-broadleaf/src/*.rs layers/trees-broadleaf/src/pass/*.rs
for k in 1 2; do
  /root/l2/l2slot env CARGO_BUILD_JOBS=4 bash -c '
    date; cargo test --release --no-run -p stw-trees-broadleaf 2>&1 | grep -E "^(error|warning)" -A12 | head -60
    cargo test --release --no-run -p stw-trees-broadleaf > /dev/null 2>&1 || exit 3
    echo tests compiled; date
    cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning: unused)|Finished" -A8 | head -40; date'
  r=$?; [ $r = 75 ] || break
done
[ $r = 3 ] && { echo compile failed; exit 1; }
STW_SKIP_GPU=1 cargo test --release -p stw-trees-broadleaf 2>&1 | grep -E "test result|FAILED|panicked"
export STW_TREE_COUNT=1
[ -x $CARGO_TARGET_DIR/release/stw ] || exit 1
WARM=90 timeout 1500 layers/trees-broadleaf/tools/cost_ab.sh /root/cb/a1 "backlit inside top" "0 0b 95 127"
