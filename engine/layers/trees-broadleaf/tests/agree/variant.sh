#!/bin/bash
# Builds the harness against another tree of layers (an unpacked branch). usage: variant.sh LAYERS DIR CROWNS
set -e
L=$1; D=$2; mkdir -p "$D"
S=${STW_DATA:-/data/stw}/tools/slang/2026.23.1
H=$L/trees-broadleaf/tests/agree
for e in leaves_v leaves_f wood_v wood_f; do
  "$S/bin/slangc" "$H/${e%_*}_twin.slang" -target cpp -stage compute -entry $e -I "$L/planet-shape/shaders" -I "$L/procgen-core/shaders" -o "$D/$e.cpp"
done
c++ -O2 -w -std=c++17 -DSLANG_PRELUDE="\"$S/include/slang-cpp-prelude.h\"" -o "$D/agree" "$H/main.cpp" "$D"/leaves_[vf].cpp "$D"/wood_[vf].cpp
cp -n "$3" "$D/crowns.bin"
