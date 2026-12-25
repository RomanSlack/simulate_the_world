#!/bin/bash
# On the pod, detached: tests and clippy of the crate, the app, then the pairs of after_rain.sh.
. /workspace/env.sh; cd /root/wt/air-wet/engine 2>/dev/null || cd /root/wt/air-wet
export CARGO_TARGET_DIR=/workspace/target/air-wet STW_SKIP_GPU=1
S="/root/l5/l5slot env CARGO_BUILD_JOBS=3"
find apps/stw layers/weather \( -name "*.slang" -o -name "*.rs" \) -exec touch {} +
echo "== test"; $S cargo test --release -p stw-weather 2>&1 | grep -E "^(test |error|warning)|-->|panicked|slot"
echo "== app"; $S cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)|-->|Finished|slot"
echo "== clippy"; $S cargo clippy --release -p stw-weather --all-targets -- -D warnings 2>&1 | grep -E "^(error|warning)|-->|Finished|slot"
unset STW_SKIP_GPU
echo "== renders"; layers/weather/tools/after_rain.sh out/after
echo "== done"
