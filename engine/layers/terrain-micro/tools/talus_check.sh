#!/bin/bash
# Pod only, inside a build slot: bench, crate tests, clippy, then the app.
set -uo pipefail
export CARGO_BUILD_JOBS=3 STW_SKIP_GPU=1
q() { grep -E "^(error|warning)|^ +-->|^test |test result|Finished|panicked" -A8 | grep -v "Compiling" | head -${1:-60}; }
cargo build --release -p stw-terrain-micro --bin talus-bench 2>&1 | q
cp "$CARGO_TARGET_DIR/release/talus-bench" /root/cb/rec2
echo "== tests"; cargo test --release -p stw-terrain-micro 2>&1 | q 90
echo "== clippy"; cargo clippy --release -p stw-terrain-micro --all-targets -- -D warnings 2>&1 | q
echo "== app"; cargo build --release -p stw-app 2>&1 | q
ls -la "$CARGO_TARGET_DIR/release/stw" /root/cb
