#!/bin/bash
# camera-optics-0015: JPEG quantisers from uniforms; render and cost of --jpeg 90.
set -u
VIEWS=" " OWNER_TIMES=1500 layers/camera-optics/tools/co15_shots.sh out/co15 jpeg90b --jpeg 90
sed -e 's/for cfg in clean default photo; do/for cfg in default jpeg; do/' -e 's/\[ \$cfg = photo \] \&\& X="--look photo"/[ $cfg = jpeg ] \&\& X="--jpeg 90"/' \
    -e "s/for cfg in ('clean', 'default', 'photo'):/for cfg in ('default', 'jpeg'):/" layers/camera-optics/tools/co15_time.sh > /tmp/co15_time_jpeg.sh
bash /tmp/co15_time_jpeg.sh "$CARGO_TARGET_DIR/release/stw" 2 2>&1 | tail -5 | tee out/co15/timing7.txt
