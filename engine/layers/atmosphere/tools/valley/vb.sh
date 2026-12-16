#!/bin/bash
# valley-bench runs on the pod: vb.sh ARGS [ARGS ...], ARGS with _ for spaces (e.g. --aod_0.05)
set -e
cargo build --release -p stw-atmosphere --bin valley-bench 2>&1 | grep -E '^error|Finished' | head -20
mkdir -p out/valley/bench
for a in "$@"; do $CARGO_TARGET_DIR/release/valley-bench out/valley/bench/engine_$a.json $(echo $a | tr _ " "); done
