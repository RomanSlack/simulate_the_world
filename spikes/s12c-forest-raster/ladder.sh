#!/usr/bin/env bash
# Engine renders for the distance ladder, compared with refs.sh output (shared GPU lock):
#   tools/gpu-lock --shared spikes/s12c-forest-raster/ladder.sh <prefix> [frames] [suns] [observers] [dists] [-- extra s12 options]
# Camera: 960x540 with LOD chosen for 1080p (--lod-h 1080), frames jittered and averaged, so each
# pixel integrates the same 2x2 block of 1080p pixels as the reference pixel.
set -uo pipefail
P=$1; shift
FR=${1:-64}
SUNS=${2:-"side60 low20 hot40"}
OBSS=${3:-"cam eye"}
DISTS=${4:-"16000 4000 1000 200 30 3 0.3"}
shift 4 2>/dev/null || shift $#
[ "${1:-}" = "--" ] && shift
B=${BIN:-${CARGO_TARGET_DIR:-/data/stw/cargo-target/forest2}/release/s12c-forest}
IMG=${STW_DATA:-/data/stw}/${S12B_DIR:-spikes/s12b}/img
for obs in $OBSS; do
  for sun in $SUNS; do
    for d in $DISTS; do
      [ -n "${NOREF:-}" ] || [ -f "$IMG/ref-$obs-$sun-$d.f32" ] || continue  # NOREF=1: render without local refs (pod)
      tag=$P-$obs-$sun-$d
      [ -f "$IMG/$tag.f32" ] && continue
      lh=""; [ "$obs" = cam ] && lh="--lod-h 1080"
      "$B" eng "$tag" --dist "$d" --sun "$sun" --obs "$obs" --frames "$FR" --res 960x540 $lh "$@" 2>&1 | tail -1
    done
  done
done
