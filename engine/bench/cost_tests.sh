#!/bin/bash
# On the pod: this crate's tests only. bench/cost_tests.sh OUT
O=$1; mkdir -p $O; export RUSTC_WRAPPER=
/root/l2/l2slot env CARGO_BUILD_JOBS=3 cargo test --release -p stw-lighting-gi --no-run > $O/test-build.log 2>&1; echo "build rc $?"; grep -E "^error|-->|Finished" $O/test-build.log | head -20
for t in $(grep -oE '\(/?[^ ]*deps/[^)]*\)' $O/test-build.log | tr -d '()'); do
  tools/gpu-lock --shared timeout 200 env CARGO_MANIFEST_DIR=$PWD/layers/lighting-gi $t --nocapture 2>&1 | grep -E "^test |test result|panicked|pages per bin|error" | tail -25
done
