#!/bin/sh
# Shader twin of the roots against src/roots.rs, on the CPU. On a pod: tools/remote layers/trees-broadleaf/tools/roots_check/run.sh
set -e
here=$(cd "$(dirname "$0")" && pwd); out=${ROOTS_OUT:-/tmp/roots_check}; mkdir -p "$out"
slang=${STW_DATA:-/data/stw}/tools/slang/2026.23.1
"$slang/bin/slangc" "$here/roots_check.slang" -target cpp -o "$out/roots_c.cpp"
g++ -O2 -w -I "$out" -I "$slang/include" "$here/main.cpp" -o "$out/check"
rustc --edition 2024 -O --test "$here/../../src/roots.rs" -o "$out/roots"
ROOTS_OUT=$out "$out/roots" --ignored points_for_the_shader > /dev/null
"$out/check" "$out/points.bin"
