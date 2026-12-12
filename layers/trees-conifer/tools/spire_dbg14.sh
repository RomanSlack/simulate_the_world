#!/bin/bash
# debug 14 (explicit crown pixels) at vv014 for this worktree's build
set -e
OUT=$(realpath -m $1)
cargo build --release -p stw-app 2>&1 | grep -E "^error" -A5 || true
STW_STAND_DEBUG=14 bench/mountains/render.sh vv014 "$OUT" --warm 60
