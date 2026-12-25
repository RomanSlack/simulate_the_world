#!/bin/bash
# Pod: check, test and build the ground history (ADR 0182). history_build.sh lab|app|test
[ -d /root/gcb2-rustup ] && export RUSTUP_HOME=/root/gcb2-rustup   # pod 4: the shared toolchain lacks std
export CARGO_BUILD_JOBS=${JOBS:-3} STW_SKIP_GPU=1
SLOT=/root/l2/l2slot; [ -x $SLOT ] || SLOT=env
case $1 in
lab) $SLOT cargo build --release -p stw-terrain-micro --bin soil-lab ;;
test) $SLOT cargo test --release -p stw-terrain-micro --lib -- history soil ;;
app) touch apps/stw/shaders/app.slang layers/terrain-micro/shaders/soil.slang; $SLOT cargo build --release -p stw-app ;;
clippy) $SLOT cargo clippy -p stw-terrain-micro --all-targets -- -D warnings ;;
esac 2>&1 | grep -v "Compiling\|Checking" | tail -60
