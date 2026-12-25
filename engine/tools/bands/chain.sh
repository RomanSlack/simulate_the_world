#!/bin/bash
# Does the ground keep its mean light as the pixel grows? Runs the shipped floor shader on the CPU
# (slangc -target cpp), on a pod: tools/remote tools/bands/chain.sh [places] [floor|rock].
# FLOOR_MEAN=0: the floors' old look.
# Exit 1 when a footprint is more than 3% off the ground it covers.
set -euo pipefail
cd "$(dirname "$0")"; E=../..
S=${SLANGC:-${STW_DATA:-/data/stw}/tools/slang/2026.23.1/bin/slangc}
O=$(mktemp -d /tmp/band-chain.XXXX)
build() { # probe, defines...
  mkdir "$O/$1"; "$S" "$1_probe.slang" "${@:2}" -I $E/layers/procgen-core/shaders -target cpp -entry main -stage compute -o "$O/$1/floor.cpp" 2>"$O/$1/log" || { cat "$O/$1/log"; exit 2; }
  g++ -std=c++17 -O2 -w -pthread -I "$O/$1" -I "$(dirname "$S")/../include" chain.cpp -o "$O/$1/chain"
}
N=${1:-2000}; bad=0
case ${2:-all} in all|floor)
  build floor -D FLOOR_MEAN="${FLOOR_MEAN:-1}"
  for k in "0 0" "0.7 0" "0 1"; do echo "== thatch, kind (0 steppe, 1 forest): $k"; "$O/floor/chain" $k "$N" || bad=1; done;;
esac
case ${2:-all} in all|rock)
  build rock; echo "== rock face, quartzite, 45 degrees"; "$O/rock/chain" 0 2 "$N" || bad=1;;
esac
exit $bad
