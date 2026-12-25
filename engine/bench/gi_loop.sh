#!/bin/bash
# lane gi: build, then bench/gi_set.sh. usage: gi_loop.sh OUT "names" [flags]
cd "$(dirname "$0")/.."
touch layers/{lighting-gi,grass,shrubs,trees-broadleaf}/shaders/*.slang apps/stw/shaders/*.slang
CARGO_BUILD_JOBS=4 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning: unused)|Finished|panicked" -A9 | tail -40
[ "${PIPESTATUS[0]}" = 0 ] || exit 1
exec bench/gi_set.sh "$@"
