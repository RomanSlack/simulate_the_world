#!/bin/bash
# Pod: shader check, table report and app build in one build slot.
#   tools/remote layers/materials/tools/crown_light_build.sh
set -uo pipefail
export RUSTUP_HOME=${FLB_RUSTUP:-/root/flb2-rustup} CARGO_BUILD_JOBS=3
SL=$(ls -d /workspace/stw/tools/slang/*/bin/slangc | tail -1)
"$SL" layers/trees-broadleaf/shaders/leaves.slang -target spirv -O2 -matrix-layout-column-major -fvk-use-entrypoint-name \
  -I layers/trees-broadleaf/shaders -I layers/planet-shape/shaders -I layers/procgen-core/shaders -o /tmp/flb2-leaves.spv || exit 1
touch layers/trees-broadleaf/shaders/*.slang layers/trees-broadleaf/src/*.rs apps/stw/shaders/app.slang layers/materials/src/*.rs
/root/l2/l2slot bash -c 'cargo build --release -p stw-materials --example crown-light 2>&1 | tail -30 && nice $CARGO_TARGET_DIR/release/examples/crown-light 100000 > /tmp/flb2-table.txt; cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning: unused)|Finished" -A9 | tail -60'
cat /tmp/flb2-table.txt
