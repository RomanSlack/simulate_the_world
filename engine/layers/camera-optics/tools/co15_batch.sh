#!/bin/bash
# camera-optics-0015 pod batch (one tools/remote session): renders with the photo signature,
# the looks, a glare variant, then the GPU timing.   tools/remote layers/camera-optics/tools/co15_batch.sh
set -u
S=layers/camera-optics/tools/co15_shots.sh
$S out/co15 after --photo-camera
VIEWS=" " $S out/co15 cine --look cinematic
VIEWS=" " $S out/co15 photo --look photo
VIEWS="vv014" OWNER_TIMES=1500 $S out/co15 glare2 --photo-camera --glare 0.02
VIEWS="vv009" OWNER_TIMES=" " $S out/co15 clean
layers/camera-optics/tools/co15_time.sh "$CARGO_TARGET_DIR/release/stw" 2 2>&1 | tail -8 | tee out/co15/timing.txt
