#!/bin/bash
# lane port-ground: check and CPU tests in one build slot
export STW_SKIP_GPU=1 RUST_BACKTRACE=1 RAYON_NUM_THREADS=4
o=out/check.txt; mkdir -p out; : > $o
cargo test -p stw-materials --lib -- --nocapture --test-threads=4 steppe >> $o 2>&1; echo "materials $?" >> $o
cargo test -p stw-shrubs --lib -- --test-threads=4 >> $o 2>&1; echo "shrubs $?" >> $o
cargo check -p stw-shrubs --examples >> $o 2>&1; echo "examples $?" >> $o
cargo check -p stw-app >> $o 2>&1; echo "app $?" >> $o
grep -E '^(error|warning: unused)|^test |test result|panicked|^(materials|shrubs|examples|app) [0-9]| --> ' $o | tail -60
