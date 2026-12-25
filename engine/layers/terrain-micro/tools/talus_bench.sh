#!/bin/bash
# The loose rock alone at its review poses, one process per pose (layers/terrain-micro/src/bin/talus-bench.rs).
# Pod: tools/remote layers/terrain-micro/tools/talus_bench.sh BINARY OUT "pose pose" [flags]; compare: BINARY --diff OUT1/pose OUT2/pose
set -uo pipefail
BIN=$1; OUT=$2; VIEWS=$3; shift 3
pose() {
  case $1 in
    castle) echo castle:40.5675,-111.6133,172,14:1.7:50 ;;
    castle-far) echo castle-far:40.5745,-111.6150,172,10:30:40 ;;
    fan) echo fan:40.65918,-111.76697,235,-14:40:50 ;;
    blanche) echo blanche:40.60069,-111.69003,150,-4:1.7:55 ;;
    olympus-air) echo olympus-air:40.6560,-111.7900,95,-8:300:45 ;;
  esac
}
for v in $VIEWS; do
  mkdir -p "$OUT/$v"
  tools/gpu-lock --shared timeout 200 "$BIN" "$(pose "$v")" --out "$OUT" "$@" 2>&1 | grep -v "^stw\|^gpu" | tee "$OUT/$v/log.txt"
done
