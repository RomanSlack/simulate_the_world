#!/bin/bash
# Builds the app and keeps the binary as /root/one-light-bin/NAME (lane one-light, on the pod).
set -o pipefail
CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-4} cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning: unused)" -A14 | head -60
[ "${PIPESTATUS[0]}" = 0 ] || { echo BUILD FAILED; exit 1; }
mkdir -p /root/one-light-bin && cp "$CARGO_TARGET_DIR/release/stw" "/root/one-light-bin/$1" && echo "built $1"
