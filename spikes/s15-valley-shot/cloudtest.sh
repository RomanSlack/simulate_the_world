#!/bin/bash
# Survey of cloud shadows over the view at candidate shot times (run on the pod through
# tools/remote, from the repo root). Used to choose the shot times; output in README.
set -e
cd spikes/s15-valley-shot
cargo build --release 2>&1 | grep -E '^(error|warning)' -A7 | head -40 || true
B=$CARGO_TARGET_DIR/release/s15-valley-shot
for t in "$@"; do
  $B cloudtest $t 2>&1 | grep -v '^terrain\|^clouds\|^sky'
done
