#!/usr/bin/env bash
# S14 correctness and appearance runs (no timings reported), one shared GPU-lock session:
#   ../../tools/gpu-lock --shared ./run.sh [quick]
# Order matters: the L3 material bake feeds the goniometer's L3 rows and the band views.
# Debugging without the GPU: VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json (lavapipe).
set -euo pipefail
cd "$(dirname "$0")"
BIN=${CARGO_TARGET_DIR:-/data/stw/cargo-target/s14}/release/s14-shrubland
Q=${1:-}
echo "== start $(date -Is) load: $(cut -d' ' -f1-3 /proc/loadavg)"
$BIN lib > ../../out/s14/lib.txt
$BIN bake $Q
$BIN gonio $Q
$BIN bands $Q
$BIN handoff $Q
echo "== end $(date -Is) load: $(cut -d' ' -f1-3 /proc/loadavg)"
