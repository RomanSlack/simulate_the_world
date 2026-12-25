#!/bin/sh
# From engine/, on a pod: picture.sh OUT_DIR. The rock face at 1, 0.5 and 0.25 m, without and with the grains.
set -e
S=${SLANGC:-$(command -v slangc)}
O=$1; mkdir -p "$O"
D=layers/geology
"$S" $D/tests/rock_grain_cpu/picture.slang -target cpp -entry picture -stage compute -matrix-layout-column-major -I $D/shaders -I layers/materials/shaders/include -I layers/procgen-core/shaders -o "$O/k.cpp"
c++ -std=c++17 -O2 -w -ffp-contract=off -DKERNEL="\"$O/k.cpp\"" $D/tests/rock_grain_cpu/picture.cpp -o "$O/picture"
for l in 2 5; do for f in 1.07 0.53 0.27; do for s in 0 64; do
    "$O/picture" "$O/lith$l-fp$f-off$s.ppm" ${f}e-3 $l 480 320 $s &
done; done; wait; done
