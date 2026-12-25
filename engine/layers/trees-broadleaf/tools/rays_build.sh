#!/bin/bash
# Pod: tests of this crate, then the app. The tests hold no GPU lock.
set -euo pipefail
export CARGO_BUILD_JOBS=3 STW_SKIP_GPU=1
find layers/trees-broadleaf layers/render-core apps/stw -name '*.rs' -o -name '*.slang' -o -name '*.wgsl' | xargs touch
/root/l2/l2slot cargo test --release -p stw-trees-broadleaf --lib 2>&1 | grep -E "^(error|warning: unused)|test result|FAILED|panicked|-->" -A6 | tail -60
/root/l2/l2slot cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)|-->|Finished" -A4 | tail -60
