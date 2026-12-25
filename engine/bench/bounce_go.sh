#!/bin/bash
# lane gi-b2, on the pod: build and test, then render if the build is good.
#   bench/bounce_go.sh OUT "names" [stw flags]
cd "$(dirname "$0")/.."; find layers/lighting-gi layers/shrubs layers/trees-conifer/stand apps/stw -name '*.slang' -newer "$CARGO_TARGET_DIR/bounce.stamp" -exec touch {} + 2>/dev/null
/root/l2/l2slot env CARGO_BUILD_JOBS=4 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning: unused)|-->|Finished|panicked|rror" | head -40
[ "${PIPESTATUS[0]}" = 0 ] || { echo BUILD FAILED; exit 1; }
touch "$CARGO_TARGET_DIR/bounce.stamp"
[ -n "${TEST:-}" ] && STW_SKIP_GPU=1 /root/l2/l2slot env CARGO_BUILD_JOBS=4 cargo test --release -p stw-lighting-gi --lib bounce 2>&1 | grep -E "^test |panicked|want|^error" 
bench/bounce_set.sh "$@"
