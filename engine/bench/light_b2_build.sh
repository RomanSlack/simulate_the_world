#!/bin/bash
# Pod: CPU tests of the long shadow march, then the app in a shared build slot; keeps the binary.
# Usage: tools/remote bench/light_b2_build.sh NAME
set -uo pipefail
touch layers/lighting-gi/shaders/*.slang layers/lighting-gi/src/*.rs apps/stw/shaders/*.slang apps/stw/src/*.rs layers/trees-broadleaf/src/pass.rs
if [ "${TEST:-1}" = 1 ]; then
  /root/l2/l2slot env CARGO_BUILD_JOBS=4 cargo test --release -p stw-lighting-gi --lib --no-run 2>&1 | grep -E "^(error|warning)" -A12 | tail -60
  STW_SKIP_GPU=1 cargo test --release -p stw-lighting-gi --lib long_shadow -- --nocapture 2>&1 | grep -vE "^ +Compiling" | tail -40
fi
/root/l2/l2slot env CARGO_BUILD_JOBS=4 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A12 | tail -60
[ "${PIPESTATUS[0]}" = 0 ] && mkdir -p /root/light-b2-bin && cp "$CARGO_TARGET_DIR/release/stw" "/root/light-b2-bin/stw-$1" && echo "kept stw-$1"
