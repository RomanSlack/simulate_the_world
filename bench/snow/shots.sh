#!/bin/bash
# Live-engine stills of the Valley View owner pose after a real 1 ft snowfall (snow-ice-0002).
# Runs on the pod (tools/remote) or locally; one gpu-lock --shared hold per shot.
#   STW_PUSH_DATA=derived/snow-ice/field/v1/20130201T1500 tools/remote bench/snow/shots.sh OUT [names...]
# Date: 2013-02-01, the first clear morning after the 2013-01-27 to 31 storm (SNODAS 28 cm at the
# pose at 06 UTC, 70 cm on Mount Olympus, 140 cm at Lone Peak; MODIS Terra 59% clear over the
# valley that day vs 8% on 01-31). Sunrise 14:42 UTC; 15:00 UTC sun az 115.6 el 3.2;
# 2013-02-02T00:30 UTC (sunset light) sun az 245.8 el 1.9.
set -euo pipefail
OUT=$(realpath -m "$1"); shift
cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A8 || true
BIN=$CARGO_TARGET_DIR/release/stw
export STW_TERRAIN_PAGES=${STW_TERRAIN_PAGES:-$STW_DATA/derived/terrain/v4}
POSE=40.701214,-111.858794
BASE="--headless --no-hud --materials analytic ${FOREST:---forest} --rock --warm 400 --taa on --shots 0 --eye 2 --size 1920x1080"
declare -A SHOT=(
  [sunrise]="--stand $POSE,156,2 --utc 2013-02-01T15:00 --snow"
  [sunrise_nosnow]="--stand $POSE,156,2 --utc 2013-02-01T15:00"
  [alpenglow]="--stand $POSE,156,2 --utc 2013-02-02T00:30 --snow"
  [alpenglow_late]="--stand $POSE,156,2 --utc 2013-02-02T00:36 --snow"
  [oquirrh_sunrise]="--stand $POSE,250,2 --utc 2013-02-01T15:00 --snow"
  [sunrise_feet]="--stand $POSE,156,-35 --utc 2013-02-01T15:00 --snow"
  [noon_feet]="--stand $POSE,200,-35 --utc 2013-02-01T19:30 --snow"
  [alpenglow_plants]="--stand $POSE,156,2 --utc 2013-02-02T00:30 --snow --trees --grass"
  [oquirrh_plants]="--stand $POSE,250,2 --utc 2013-02-01T15:00 --snow --trees --grass"
  [grass_near]="--stand $POSE,200,-12 --utc 2013-02-01T19:30 --snow --trees --grass"
  [drift_near]="--stand $POSE,205,-15 --utc 2013-02-01T15:30 --snow --trees --grass"
  [drift_near_back]="--stand $POSE,25,-15 --utc 2013-02-01T15:30 --snow --trees --grass"
  [sparkle_toward]="--stand $POSE,115,-10 --utc 2013-02-01T15:30 --snow --trees --grass"
  [sparkle_near]="--stand $POSE,130,-35 --utc 2013-02-01T15:30 --snow --trees --grass"
  [sunrise_trees_grass]="--stand $POSE,156,2 --utc 2013-02-01T15:00 --snow --trees --grass"
)
NAMES=("$@"); [ ${#NAMES[@]} -gt 0 ] || NAMES=(sunrise sunrise_nosnow alpenglow oquirrh_sunrise sunrise_trees_grass)
for n in "${NAMES[@]}"; do
  mkdir -p "$OUT/$n"
  tools/gpu-lock --shared timeout -k 10 600 "$BIN" $BASE ${SHOT[$n]} ${STW_EXTRA:-} --shots-dir "$OUT/$n" > "$OUT/$n/log.txt" 2>&1 \
    && echo "$n ok" || { echo "$n failed"; tail -5 "$OUT/$n/log.txt"; }
done
