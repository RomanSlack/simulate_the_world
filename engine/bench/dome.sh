#!/bin/bash
# Full sky dome at a stand, as five 90 degree HDR stills, integrated by bench/dome.py (lane shade-truth).
# Runs on the pod: STW_REMOTE_WT=/root/wt tools/remote bench/dome.sh OUT_DIR NAME LAT,LON EYE [stw flags...]
# The raw buffers stay in RAW (default: a new folder in /root/dome-raw), outside the synced worktree.
set -euo pipefail
OUT=$(realpath -m "$1"); N=$2; AT=$3; EYE=$4; shift 4
RAW=${RAW:-/root/dome-raw/$(date +%Y%m%d-%H%M%S)-$N}
mkdir -p "$OUT" "$RAW"
P=""
for v in n:0,0 e:90,0 s:180,0 w:270,0 u:0,90; do P+="$N-${v%%:*}:$AT,${v#*:}:$EYE:90;"; done
STW_DUMP_LIGHT=1 tools/gpu-lock --shared timeout 280 "$CARGO_TARGET_DIR/release/stw" --headless --no-hud --shots 0 --shots-dir "$RAW" \
  --size 768x768 --warm "${WARM:-120}" --stand "$AT,0,0" --poses "$P" "$@" > "$OUT/$N.log" 2>&1 || { tail -5 "$OUT/$N.log"; exit 1; }
python3 bench/dome.py "$RAW" "$N" | tee "$OUT/$N.txt"
for v in n e s w u; do python3 -c "
from PIL import Image; import sys
Image.open('$RAW/$N-$v-shot-00000.ppm').save('$OUT/$N-$v.jpg', quality=88)"; done
