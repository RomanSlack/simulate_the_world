#!/usr/bin/env bash
# S14 correctness and appearance runs (no timings reported). Run directly, NOT inside gpu-lock:
#   ./run.sh [quick] [stage...]      stages: bake gonio bands handoff (default: all, in that order)
# Writes one chunk per line to out/s14/todo-run.txt and drains it through queue.sh in shared
# GPU-lock holds of about 3.5 minutes. Results are merged into out/s14/*.json per chunk, so a
# rerun of one stage or chunk replaces only its rows. The L3 bake feeds gonio L3 rows and the
# band views, so keep the order.
# Debugging without the GPU: VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json ./run.sh quick
set -uo pipefail
cd "$(dirname "$0")"
Q=""
if [ "${1:-}" = "quick" ]; then Q="quick"; shift; fi
STAGES=${*:-bake gonio bands handoff}
LIST=../../out/s14/todo-run.txt
mkdir -p ../../out/s14
: > "$LIST"
for st in $STAGES; do
  case $st in
    bake) for c in sage oak; do for k in 1 2 3 4; do echo "bake $Q only=$c frac=$k"; done; done ;;
    gonio) for c in sage oak; do for l in 0 1 2 3; do echo "gonio $Q only=$c level=$l"; done; done ;;
    bands) for t in sage oak; do for s in side hot; do for d in 0.3 5 50 300 2000 10000; do echo "bands $Q $t $s dist=$d"; done; done; done ;;
    handoff) for t in sage oak; do for s in Side Hot; do echo "handoff $Q target=$t sun=$s"; done; done ;;
  esac
done >> "$LIST"
./queue.sh shared "$LIST"
