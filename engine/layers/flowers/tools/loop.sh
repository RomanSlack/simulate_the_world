#!/bin/bash
# One iteration on the pod: build, then render views. loop.sh OUT "views" [flags]
set -euo pipefail
export CARGO_BUILD_JOBS=6
cargo build --release -p stw-app 2>&1 | grep -E "^(warning: unused|error|  *-->|.*Finished)|error" -A6 | tail -${LINES_MAX:-60}
[ $# -eq 0 ] || layers/flowers/tools/views.sh "$@"
