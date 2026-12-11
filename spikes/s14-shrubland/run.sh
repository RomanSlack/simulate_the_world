#!/usr/bin/env bash
# S14 correctness and appearance runs (no timings reported). Run directly, NOT inside gpu-lock:
#   ./run.sh [quick] [stage...]      stages: bake gonio bands handoff (default: all, in that order)
# Every chunk is its own short `gpu-lock --shared` hold (AGENTS.md: about 5 minutes at most),
# capped by `timeout`; results are merged into out/s14/*.json per chunk, so a rerun of one
# stage or chunk replaces only its rows. The L3 bake feeds gonio L3 rows and the band views.
# Debugging without the GPU: VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json ./run.sh quick
set -uo pipefail
cd "$(dirname "$0")"
BIN=${CARGO_TARGET_DIR:-/data/stw/cargo-target/s14}/release/s14-shrubland
Q=""
if [ "${1:-}" = "quick" ]; then Q="quick"; shift; fi
STAGES=${*:-bake gonio bands handoff}
LOCK=../../tools/gpu-lock
chunk() { echo "== $(date +%T) $*"; $LOCK --shared timeout 330 "$BIN" "$@" || echo "!! chunk failed ($?): $*"; }
for st in $STAGES; do
  case $st in
    bake) for c in sage oak; do for k in 1 2 3 4; do chunk bake $Q only=$c frac=$k; done; done ;;
    gonio) for c in sage oak; do for l in 0 1 2 3; do chunk gonio $Q only=$c level=$l; done; done ;;
    bands) for t in sage oak; do for s in side hot; do for d in 0.3 5 50 300 2000 10000; do chunk bands $Q $t $s dist=$d; done; done; done ;;
    handoff) for t in sage oak; do for s in Side Hot; do chunk handoff $Q target=$t sun=$s; done; done ;;
  esac
done
echo "== $(date +%T) done"
