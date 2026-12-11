#!/usr/bin/env bash
# Build and measure one or more feature sets.
#   ./run.sh [--quick] <features|base>:<tag> ...
# e.g. ./run.sh --quick base:base needles:e01-needles
set -euo pipefail
cd "$(dirname "$0")"
export CARGO_TARGET_DIR=/data/stw/cargo-target/s5b
cargo build --release 2>&1 | grep -E "^(error|warning)" -A8 || true
bin="$CARGO_TARGET_DIR/release/s5b-conifer-realism"
quick=""
for a in "$@"; do
  if [ "$a" = "--quick" ]; then quick="--quick"; continue; fi
  feats="${a%%:*}"
  tag="${a#*:}"
  "$bin" measure "$feats" "$tag" $quick
done
