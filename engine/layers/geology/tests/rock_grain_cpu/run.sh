#!/bin/sh
# From engine/, on a pod: the tests of src/rock_grain.rs and the shader against it. No cargo, seconds.
set -e
S=${SLANGC:-$(command -v slangc)}
O=$(mktemp -d)
D=layers/geology
"$S" $D/tests/rock_grain_cpu/probe.slang -target cpp -entry probe -stage compute -I $D/shaders -I layers/materials/shaders/include -I layers/procgen-core/shaders -o "$O/k.cpp"
c++ -std=c++17 -O2 -w -ffp-contract=off -DKERNEL="\"$O/k.cpp\"" $D/tests/rock_grain_cpu/main.cpp -o "$O/probe"
rustc --edition 2024 -O --test $D/src/rock_grain.rs -o "$O/test"
STW_RG_PROBE="$O/probe" "$O/test" --include-ignored --nocapture "$@"
