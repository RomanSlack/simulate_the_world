#!/bin/bash
# Pod: build and run soil-lab, one JPEG per view. tools/remote layers/terrain-micro/tools/soil_lab.sh OUT [views...]
set -e
O=$1; shift; mkdir -p "$O"
touch layers/terrain-micro/shaders/soil.slang
cargo build --release -p stw-terrain-micro --bin soil-lab 2>&1 | grep -E '^(error|warning)|slangc failed' -A12 | head -50 || true
tools/gpu-lock --shared timeout 60 "$CARGO_TARGET_DIR/release/soil-lab" "$O" "$@"
python3 -c "
import sys,glob
from PIL import Image
for f in glob.glob('$O/*.ppm'): Image.open(f).save(f[:-3]+'jpg',quality=92)"
rm -f "$O"/*.ppm
