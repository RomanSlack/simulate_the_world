#!/bin/bash
# One round on the pod: build, the new pictures, pairs against OLD_DIR's old ones, then the crate's tests.
# deposit_loop.sh OUT OLD_DIR "views" [stw flags]
set -uo pipefail
OUT=$1; OLD=$2; VIEWS=$3; shift 3
mkdir -p "$OUT/old" && cp -n "$OLD"/old/*.jpg "$OUT/old/"
layers/terrain-micro/tools/deposit_check.sh "$OUT" "$VIEWS" new "$@"
export RUSTUP_HOME=/root/boulders-b2-rustup CARGO_TARGET_DIR=/root/target/boulders-b2
STW_SKIP_GPU=1 /root/l2/l2slot env CARGO_BUILD_JOBS=3 cargo test --release -p stw-terrain-micro --lib 2>&1 | grep -E "^test |panicked|^error|gap|small at|result" -A3 | tail -40
