#!/bin/bash
# Tussock work loop (grass-b2), on the pod: build, crate tests, then views of grass_views.sh.
#   tools/remote env TEST=40 bench/tuft_go.sh OUT "views" [stw flags]
set -uo pipefail
export CARGO_BUILD_JOBS=4 STW_SKIP_GPU=1
SLOT=$(command -v /root/l2/l2slot)
if [ -n "${TEST:-}" ]; then
  $SLOT cargo test --release --no-run -p stw-grass 2>&1 | grep -E "^error|panicked|\.slang\(" -A9 && exit 1
  cargo test --release -p stw-grass -- --nocapture 2>&1 | grep -v Compiling | tail -"$TEST"
fi
[ -n "${1+x}" ] || exit 0
$SLOT cargo build --release -p stw-app > /tmp/gb2-app.log 2>&1; rc=$?
[ $rc = 0 ] || { echo "app build failed: $rc"; grep -E "^error|panicked|\.slang\(|no build slot" -A9 /tmp/gb2-app.log | head -60; exit $rc; }
echo "built $(date +%T)"
[ -n "$1" ] || exit 0
NOBUILD=1 exec bench/grass_views.sh "$@"
