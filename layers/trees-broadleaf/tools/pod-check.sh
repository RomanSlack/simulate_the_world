#!/bin/bash
# Pod: run the crate's tests (GPU test under the shared lock) and the placement probe.
set -uo pipefail
cargo test --release -p stw-trees-broadleaf --no-run 2>&1 | grep -E "^(error|warning)" -A8
tools/gpu-lock --shared cargo test --release -p stw-trees-broadleaf 2>&1 | grep -E "^test |test result|panicked|measured"
$CARGO_TARGET_DIR/release/broadleaf-probe 40.701214 -111.858794 3000 /workspace/stw/derived/ecology/field/v1/valley | grep -v "^ *[0-9.]* m az"
