#!/bin/bash
# lane hour-sum, on the pod, inside a build slot: what the hand-over needs from the compiler.
export PATH=/root/l5/bin:$PATH # repeats a crashed linker
STW_SKIP_GPU=1 cargo test --release -p stw-atmosphere --test hours -- --nocapture; echo "HOURS exit $?"
cargo check --release -p stw-app; echo "APP CHECK exit $?"
cargo build --release -p stw-app; echo "APP BUILD exit $?"
