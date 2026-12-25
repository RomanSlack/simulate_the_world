#!/bin/bash
# Re-bakes the ground-following paths (only needed when the terrain pages change): tools/remote bench/motion/probe.sh
set -euo pipefail
O=/dev/shm/motion-probe; mkdir -p $O
python3 bench/motion/make_paths.py probe $O
tools/gpu-lock --shared timeout 200 "$CARGO_TARGET_DIR/release/stw" --headless --no-hud --size 320x180 --path $O/probe.path.toml \
  --shots "$(cat $O/shots.txt)" --shots-dir $O/ppm --warm 2 > $O/log.txt 2>&1 || { tail -5 $O/log.txt; exit 1; }
python3 bench/motion/make_paths.py bake $O/log.txt; rm -rf $O/ppm
