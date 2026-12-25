#!/bin/bash
# Crate tests (no GPU) and clippy on the pod: check.sh crate...
set -uo pipefail
export CARGO_BUILD_JOBS=6 STW_SKIP_GPU=1
for c in "$@"; do
  cargo test --release -p "$c" -- --nocapture 2>&1 | grep -E "^error|panicked|tris,|test result|warning: unused|assert" -A3 | tail -70
  cargo clippy --release -p "$c" --all-targets -- -D warnings 2>&1 | grep -E "^(error|warning)" -A8 | tail -60
done
