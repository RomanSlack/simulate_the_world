#!/bin/bash
# Near grass blade "dots" test (lead, 2026-12-12): summer near view, STW_GRASS_AA off/on x TAA on/off.
#   tools/remote bench/snow/grass_dots.sh   (after a build; uses $CARGO_TARGET_DIR/release/stw)
set -u
O=out/snow/dots; mkdir -p $O
B=$CARGO_TARGET_DIR/release/stw
V="--headless --no-hud --materials analytic --trees --grass --rock --warm 400 --shots 0 --stand 40.701214,-111.858794,200,-12 --eye 2 --size 1920x1080 --utc 2012-06-25T19:30"
for aa in 0 1; do for taa in on off; do
  STW_GRASS_AA=$aa tools/gpu-lock --shared timeout -k 10 300 $B $V --taa $taa --shots-dir $O/aa${aa}_taa_$taa > $O/aa${aa}_taa_$taa.log 2>&1 || tail -3 $O/aa${aa}_taa_$taa.log
done; done
