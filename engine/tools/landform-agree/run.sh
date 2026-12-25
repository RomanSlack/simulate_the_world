#!/bin/bash
# On a pod, from engine/: tools/remote tools/landform-agree/run.sh
# Builds first, then holds the GPU lock only for the run.
set -euo pipefail
export SLANGC=${SLANGC:-$STW_DATA/tools/slang/2026.23.1/bin/slangc}
touch tools/landform-agree/src/main.rs # rsync keeps old file times, cargo would keep the old binary
CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-3} nice -n 15 cargo build --release --manifest-path tools/landform-agree/Cargo.toml
exec tools/gpu-lock --shared timeout 100 "$CARGO_TARGET_DIR/release/landform-agree" "$@"
