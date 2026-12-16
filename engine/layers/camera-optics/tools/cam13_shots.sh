#!/bin/bash
# camera-optics-0013 before/after on the pod:
#   tools/remote layers/camera-optics/tools/cam13_shots.sh OUT
# vv014 at --aod 0.02 (vv014 scoring rule): shadow chroma off (before), on, on + the
# measured lens vignetting (Nikon AF-S DX 18-55mm f/3.5-5.6G VR at 55 mm f/5.6, lensfun
# slr-nikon.xml: k1 -0.8226, k2 0.6387, k3 -0.2484). vv003 and the owner view, off and on,
# for the midtone check. Then orbit_shots_check on the Dive with the new default.
set -euo pipefail
OUT=${1:?out}
cargo build --release -p stw-app 2>&1 | grep -E '^error|Finished' | head -3
LENS=-0.8226,0.6387,-0.2484
VIEWS="vv014 vv003 owner" layers/camera-optics/tools/dull_shots.sh "$OUT/off" --no-shadow-chroma --aod 0.02 > "$OUT.off.log" 2>&1 || true
VIEWS="vv014 vv003 owner" layers/camera-optics/tools/dull_shots.sh "$OUT/on" --aod 0.02 > "$OUT.on.log" 2>&1 || true
VIEWS="vv014" layers/camera-optics/tools/dull_shots.sh "$OUT/lens" --aod 0.02 --lens-vignetting $LENS > "$OUT.lens.log" 2>&1 || true
mkdir -p "$OUT/orbit" "$OUT/orbit_off"
python3 layers/atmosphere/tools/orbit_shots_check.py --stw "$CARGO_TARGET_DIR/release/stw" "$OUT/orbit" > "$OUT/orbit.log" 2>&1 || echo "orbit check exit $?"
tail -5 "$OUT/orbit.log"
# the same Dive stills without the shadow chroma, for the before/after difference
nice -n 5 tools/gpu-lock --shared timeout 280 "$CARGO_TARGET_DIR/release/stw" --headless --shots 0,600,1200,1800,2400,3600 \
  --warm 30 --size 960x540 --no-hud --shots-dir "$OUT/orbit_off" --no-shadow-chroma > "$OUT/orbit_off.log" 2>&1 || echo "orbit_off exit $?"
ls "$OUT"/*/
