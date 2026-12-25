#!/bin/bash
# Pod: compile and run the CPU tests of the long shadow march, then build the app; keeps the binary.
# Usage: tools/remote /root/l2/l2slot bench/light_b2_build2.sh NAME   (one slot for both compiles)
set -uo pipefail
export CARGO_BUILD_JOBS=4 STW_SKIP_GPU=1
touch layers/lighting-gi/build.rs layers/lighting-gi/shaders/*.slang layers/lighting-gi/src/*.rs apps/stw/shaders/*.slang apps/stw/src/*.rs layers/trees-broadleaf/src/pass.rs
echo "slot at $(date +%T)"
if [ "${TEST:-1}" = 1 ]; then
  cargo test --release -p stw-lighting-gi --lib long_shadow -- --nocapture 2>&1 | grep -vE "^ +Compiling" | tail -60
  [ "${PIPESTATUS[0]}" = 0 ] || { echo "tests failed at $(date +%T)"; [ "${KEEP_GOING:-0}" = 1 ] || exit 1; }
fi
cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A12 | tail -60
[ "${PIPESTATUS[0]}" = 0 ] && mkdir -p /root/light-b2-bin && cp "$CARGO_TARGET_DIR/release/stw" "/root/light-b2-bin/stw-$1" && echo "kept stw-$1 at $(date +%T)"
