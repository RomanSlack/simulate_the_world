#!/bin/bash
# Render shots on the pod (through tools/remote, from the repo root):
#   tools/remote spikes/s15-valley-shot/run.sh <shot> <stage> [extra render args]
# CPU render (no GPU), then the camera-optics observer under a shared GPU lock
# (or on llvmpipe with S15_SOFTWARE=1, which needs no lock).
# Outputs: $STW_DATA/spikes/s15/<shot>-s<stage>.{rgbf32,json,png,jpg,display.json}
set -e
shot=$1; stage=$2; shift 2
(cd spikes/s15-valley-shot && cargo build --release 2>&1 | grep -E '^(error|warning)' -A7 | head -40) || true
B=$CARGO_TARGET_DIR/release/s15-valley-shot
$B render "$shot" --stage "$stage" "$@" 2>&1 | grep -v '^row'
tag=$shot-s$stage
for a in "$@"; do [ "$prev" = "--tag" ] && tag=$a; prev=$a; done
if [ -n "${S15_SOFTWARE:-}" ]; then
  "$B" display "$tag"   # llvmpipe: no GPU touched
else
  tools/gpu-lock --shared "$B" display "$tag"
fi
