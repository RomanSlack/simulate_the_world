#!/bin/bash
# Flicker on the vv009 walk path, both ways of drawing the steppe: bench/valley_floor_walk.sh RUN  (on the pod)
# Raw frames stay in /root/vfb2-raw/RUN; use a new RUN each time, nothing is deleted.
set -uo pipefail
for m in ${MODES:-1 2}; do
  d=/root/vfb2-raw/$1/walk-m$m; mkdir -p "$d"
  STW_STEPPE=$m tools/gpu-lock --shared timeout 250 "$CARGO_TARGET_DIR/release/stw" --headless --no-hud --path vv009-walk --utc 2012-06-25T21:00 --size 1280x960 \
    --trees --shrubs --rock --forest --materials analytic --shots "$(seq -s, 60 71)" --shots-dir "$d" --warm 60 > "$d/log.txt" 2>&1 || tail -3 "$d/log.txt"
done
nice python3 bench/tools/flicker.py /root/vfb2-raw/$1/walk-m*
