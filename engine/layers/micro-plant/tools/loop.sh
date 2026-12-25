#!/bin/bash
# One iteration on the pod: build, then the zoom strip. loop.sh OUT "distances" [flags]
set -euo pipefail
export CARGO_BUILD_JOBS=6
cargo build --release -p stw-app 2>&1 | grep -E "error|Finished" -A8 | tail -50
[ $# -eq 0 ] || layers/micro-plant/tools/zoom.sh "$@"
