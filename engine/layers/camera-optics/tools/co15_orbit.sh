#!/bin/bash
# camera-optics-0015 Dive check on the pod: orbit stills with the photo signature (default) and clean.
set -u
B=$CARGO_TARGET_DIR/release/stw
python3 layers/atmosphere/tools/orbit_shots_check.py out/co15/orbit_default --stw "$B" --sheet out/co15/orbit_default.jpg 2>&1 | tail -12
mkdir -p out/co15/orbit_clean
tools/gpu-lock --shared timeout 280 "$B" --headless --shots 0,600,1200,1800,2400,3600 --warm 30 --size 960x540 --no-hud --shots-dir out/co15/orbit_clean --clean-camera > out/co15/orbit_clean.log 2>&1
python3 layers/atmosphere/tools/orbit_shots_check.py out/co15/orbit_clean --sheet out/co15/orbit_clean.jpg 2>&1 | tail -12
rm -f out/co15/orbit_*/*.ppm
