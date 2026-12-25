#!/bin/bash
# The crate's CPU tests and clippy, no app build (ADR 0187).
# Pod: STW_REMOTE_WT=/root/wt tools/remote layers/terrain-micro/tools/deposit_test.sh
set -uo pipefail
[ -d /root/boulders-b2-rustup ] && export RUSTUP_HOME=/root/boulders-b2-rustup
export CARGO_TARGET_DIR=/root/target/boulders-b2 CARGO_BUILD_JOBS=3 STW_SKIP_GPU=1
mkdir -p out/test
/root/l2/l2slot bash -c 'cargo test --release -p stw-terrain-micro --lib --no-fail-fast -- --nocapture; echo "test exit $?"; cargo clippy --release -p stw-terrain-micro -p stw-geology --all-targets -- -D warnings; echo "clippy exit $?"' > out/test/log.txt 2>&1
grep -E "^error|slangc failed|^test |panicked|test result| exit |l2slot:" -A6 out/test/log.txt | head -150
