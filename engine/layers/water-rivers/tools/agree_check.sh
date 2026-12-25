#!/bin/bash
# Pod: tests and lints of the water crates, then the app; log in /root/agree-water-out (a sync
# empties out/). Each compile takes one build slot, tests run outside it.
set -u
J="env CARGO_BUILD_JOBS=3 STW_SKIP_GPU=1"
echo "TEST BUILD $(date +%T)"
/root/l2/l2slot $J cargo test --no-run -p stw-water-rivers -p stw-water-lakes 2>&1 | grep -v "^ *Compiling" | tail -40
echo "TESTS $(date +%T)"
$J cargo test -p stw-water-rivers -p stw-water-lakes 2>&1 | grep -v "^ *Compiling" | tail -90
echo "APP BUILD $(date +%T)"
/root/l2/l2slot $J cargo build --release -p stw-app 2>&1 | tail -15
echo "LINTS $(date +%T)"
/root/l2/l2slot $J cargo clippy --all-targets -p stw-water-rivers -p stw-water-lakes -- -D warnings 2>&1 | tail -30
echo "CHECK DONE $(date +%T)"
