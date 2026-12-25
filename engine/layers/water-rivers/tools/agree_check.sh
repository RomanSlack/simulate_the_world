#!/bin/bash
# Pod: near/far table of the river forms, then this crate's tests and lints (one build slot).
set -u
nice python3 layers/water-rivers/tools/agree_forms.py > out/agree_forms_new.txt
/root/l2/l2slot env CARGO_BUILD_JOBS=3 cargo clippy --all-targets -p stw-water-rivers -- -D warnings 2>&1 | tail -25
/root/l2/l2slot env CARGO_BUILD_JOBS=3 cargo test --no-run -p stw-water-rivers 2>&1 | tail -5
STW_SKIP_GPU=1 cargo test -p stw-water-rivers 2>&1 | tail -40
