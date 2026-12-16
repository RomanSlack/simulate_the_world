#!/usr/bin/env bash
# Brute-force references for the distance ladder (shared GPU lock; correctness, not timing):
#   tools/gpu-lock --shared spikes/s12-forest/refs.sh [spp] [suns] [observers] [dists]
# Rendered at 960x540: each reference pixel integrates a 2x2 block of 1080p pixels (spp jitter
# over the pixel); the engine is compared at the same size with --lod-h 1080.
# Writes $STW_DATA/spikes/s12/img/ref-<obs>-<sun>-<dist>.{f32,json,png}; skips existing ones.
set -uo pipefail
SPP=${1:-32}
SUNS=${2:-"side60 low20 hot40"}
OBSS=${3:-"cam eye"}
DISTS=${4:-"16000 4000 1000 200 30 3 0.3"}
B=${BIN:-/data/stw/cargo-target/s12/release/s12-forest}
IMG=${STW_DATA:-/data/stw}/spikes/s12/img
for obs in $OBSS; do
  for sun in $SUNS; do
    for d in $DISTS; do
      tag=ref-$obs-$sun-$d
      [ -f "$IMG/$tag.f32" ] && continue
      "$B" ref "$tag" --dist "$d" --sun "$sun" --obs "$obs" --spp "$SPP" --res 960x540 2>&1 | tail -1
    done
  done
done
