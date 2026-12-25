#!/bin/bash
# On a pod: tests with counts and clippy, then the app build (fast-flowers). Logs to out/fast/.
set -uo pipefail
mkdir -p out/fast
export CARGO_BUILD_JOBS=3
STW_SKIP_GPU=1 cargo test --release -p stw-flowers -- --include-ignored --nocapture > out/fast/test.txt 2>&1; echo "test $?"
cargo clippy --release -p stw-flowers --all-targets -- -D warnings > out/fast/clippy.txt 2>&1; echo "clippy $?"
[ -n "${APP:-}" ] && { cargo build --release -p stw-app > out/fast/app.txt 2>&1; echo "app $?"; }
true
