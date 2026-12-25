#!/bin/bash
# lane gi-b2, on the pod: build, test, then render if the build is good. Everything goes to LOG, so a
# lost connection loses nothing. Images go to /tmp/gi-b2-out/NAME (outside the synced worktree).
#   setsid bench/bounce_go.sh NAME "views" [stw flags] > LOG 2>&1 &
cd "$(dirname "$0")/.."; O=/tmp/gi-b2-out/$1; V=$2; shift 2; mkdir -p "$O"
touch layers/lighting-gi/shaders/*.slang layers/shrubs/shaders/*.slang layers/trees-conifer/stand/shaders/*.slang apps/stw/shaders/*.slang
/root/l2/l2slot env CARGO_BUILD_JOBS=4 cargo build --release -p stw-app > "$O/build.txt" 2>&1 || { echo BUILD FAILED; grep -E -A12 "^error" "$O/build.txt" | head -80; tail -3 "$O/build.txt"; exit 1; }
echo "built $(date +%T)"
if [ -n "${TEST:-}" ]; then
  STW_SKIP_GPU=1 /root/l2/l2slot env CARGO_BUILD_JOBS=4 cargo test --release -p stw-lighting-gi --lib bounce 2>&1 | grep -E "^test |panicked|want|^error"
fi
bench/bounce_set.sh "$O" "$V" "$@"
echo "done $(date +%T)"
