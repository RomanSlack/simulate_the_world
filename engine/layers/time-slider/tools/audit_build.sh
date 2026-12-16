#!/bin/bash
# time-slider-0001: build apps/stw on the pod in this worktree's target dir (seeded from a
# sibling's target to reuse third-party builds). Run through tools/remote.
set -euo pipefail
T=$CARGO_TARGET_DIR
if [ ! -d "$T/release" ] && [ -d /workspace/target/wt-base/release ]; then
  mkdir -p "$T" && cp -r /workspace/target/wt-base/release "$T/"
fi
CARGO_BUILD_JOBS=24 nice -n 10 cargo build --release -p stw-app 2>&1 | tail -3
ls -la "$T/release/stw"
