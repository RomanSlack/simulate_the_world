#!/bin/bash
# water-rivers-0009: owner view coverage debug and shaded stills per footprint mode
# (STW_RIVERS_ANISO 0 isotropic as 0004, 1 area-matched, 2 major axis).
#   tools/remote layers/water-rivers/tools/far_shots.sh
set -u
O=out/far; mkdir -p $O
B=$CARGO_TARGET_DIR/release/stw
nice -n 10 cargo build --release -p stw-app 2>&1 | grep -E "^error|Finished" | tail -2
OWN="--headless --no-hud --size 1920x1080 --utc 2012-06-25T21:00 --clouds --trees --grass --materials analytic --rivers --stand 40.701214,-111.858794,156,2 --warm 90 --shots 0"
for m in ${MODES:-0 1 2}; do
  for arm in debug on; do
    E="STW_RIVERS_ANISO=$m"; [ $arm = debug ] && E="$E STW_RIVERS_DEBUG=1"
    env $E tools/gpu-lock --shared timeout 280 $B $OWN --shots-dir $O/owner_${arm}_$m > $O/owner_${arm}_$m.log 2>&1 || tail -3 $O/owner_${arm}_$m.log
  done
done
