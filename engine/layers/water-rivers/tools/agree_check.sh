#!/bin/bash
# Pod: tests and lints of the water crates and a check of the app; run from engine/ and send the
# output outside the synced folder. Each compile takes one build slot, tests run outside it.
set -u
J="env CARGO_BUILD_JOBS=3 STW_SKIP_GPU=1"
for c in stw-water-rivers stw-water-lakes; do
  echo "BUILD $c $(date +%T)"
  /root/l2/l2slot $J cargo test --no-run -p $c 2>&1 | grep "^error\|warning: unused\|Executable" | cut -c1-200
  echo "TESTS $c $(date +%T)"
  $J cargo test -p $c 2>&1 | grep "^test \|test result\|panicked\|^error" | cut -c1-240
done
echo "LINTS $(date +%T)"
/root/l2/l2slot $J cargo clippy --all-targets -p stw-water-rivers -p stw-water-lakes -- -D warnings 2>&1 | tail -15 | cut -c1-240
echo "APP CHECK $(date +%T)"
/root/l2/l2slot $J cargo check -p stw-app 2>&1 | tail -15 | cut -c1-240
echo "CHECK DONE $(date +%T)"
