#!/bin/bash
# One round for ADR 0165 on the pod: crate tests and app build in one build slot, then the pictures.
# tools/remote bench/rock_blocks_go.sh ROUND "views" [base]
set -uo pipefail
R=$1; V=$2
slot() { for _ in 1 2 3; do /root/l2/l2slot "$@"; local rc=$?; [ $rc = 75 ] || return $rc; done; return 75; }
slot bash -c 'export CARGO_BUILD_JOBS=3; cargo build --release -p stw-app 2>&1 | grep -E "^error|panicked|slangc failed|-->|Finished" | head -30; STW_SKIP_GPU=1 cargo test --release -p stw-geology --lib blocks -- --nocapture 2>&1 | tail -40; exit 0'
date
[ -x "$CARGO_TARGET_DIR/release/stw" ] || { echo "error: no binary"; exit 1; }
STW_ROCK_BLOCKS=1 bench/rock_blocks.sh "out/$R" "$V"
[ "${3:-}" = base ] && bench/rock_blocks.sh out/base "$V"
date
