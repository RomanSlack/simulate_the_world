#!/bin/bash
# Build, then render review poses: layers/clouds/tools/photo/loop.sh OUT_DIR [names...] (on the pod)
set -euo pipefail
touch layers/clouds/shaders/*.slang
CARGO_BUILD_JOBS=6 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning: unused)|panicked|slangc failed|slang\(|Finished|-->" | head -40
[ "${PIPESTATUS[0]}" = 0 ] || exit 1
exec layers/clouds/tools/photo/views.sh "$@"
