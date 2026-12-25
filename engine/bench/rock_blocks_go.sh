#!/bin/bash
# One round for ADR 0165 on the pod: shader check, crate tests and app build in one build slot, then
# the pictures, new and old at each pose.
# tools/remote bench/rock_blocks_go.sh ROUND "views" [base]
set -uo pipefail
R=$1; V=$2
slangc=${SLANGC:-$(ls "$STW_DATA"/tools/slang/*/bin/slangc | head -1)}
mkdir -p /root/raw/terrain-b-b2
"$slangc" layers/geology/shaders/rock.slang -target spirv -O2 -matrix-layout-column-major -fvk-use-entrypoint-name -I layers/geology/shaders \
  -I layers/materials/shaders/include -I layers/procgen-core/shaders -o /root/raw/terrain-b-b2/rock.spv > /root/raw/terrain-b-b2/slang.log 2>&1 \
  || { grep -A6 "^error" /root/raw/terrain-b-b2/slang.log; echo "error: shader"; exit 1; }
echo "shader compiles"; date
/root/l2/l2slot bash -c 'export CARGO_BUILD_JOBS=4
STW_SKIP_GPU=1 cargo test --release -p stw-geology --lib blocks -- --nocapture 2>&1 | grep -vE "Compiling|warning: The" | tail -50; date
cargo build --release -p stw-app 2>&1 | grep -E "^error|panicked|slangc failed|-->|Finished" | head -30; exit "${PIPESTATUS[0]}"' || { echo "error: build or slot"; exit 1; }
date
for v in $V; do
  STW_ROCK_BLOCKS=1 bench/rock_blocks.sh "out/$R" "$v"
  [ "${3:-}" = base ] && bench/rock_blocks.sh out/base "$v"
done
date
