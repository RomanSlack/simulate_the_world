#!/bin/bash
# Stills of the oak brush in one process, so the scene loads once and takes one GPU slot.
# On the pod: layers/shrubs/tools/stills.sh OUT_DIR "vv014 air low oak30 mid foot oakeye" [extra stw flags...]
# A view may carry a tag (vv014@a). Builds first, unless BIN names a binary. WARM (default 100) frames per still.
set -uo pipefail
OUT=$(realpath -m "$1"); VIEWS=$2; shift 2; mkdir -p "$OUT/raw"
if [ -z "${BIN:-}" ]; then
  touch layers/shrubs/shaders/*.slang
  cargo build --release -p stw-app 2>&1 | grep -E "^ *(error|thread)" -A14
  [ "${PIPESTATUS[0]}" = 0 ] || { echo "BUILD FAILED"; exit 1; }
  # a copy: a later build must not swap the binary under a queued render
  mkdir -p /root/shrubs-bin; BIN=/root/shrubs-bin/$(basename "$OUT"); cp "$CARGO_TARGET_DIR/release/stw" "$BIN"
fi
O=40.6700,-111.7900
declare -A P=(
  [vv014]="40.684627,-111.797970,145.63,14.64:5:16.2"
  [air]="40.6560,-111.7900,95,-8:300:45"
  [low]="$O,110,-15:120:45"
  [oak30]="$O,110,-12:25:50"
  [mid]="$O,110,-6:60:50"
  [foot]="40.6790,-111.7930,140,-8:60:35"
  [oakeye]="$O,110,2:1.7:40"
)
poses=$(for v in $VIEWS; do printf '%s:%s;' "$v" "${P[${v%%@*}]}"; done)
tools/gpu-lock --shared timeout "${LIMIT:-300}" "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw" --warm "${WARM:-100}" \
  --stand 40.684627,-111.797970,145.63,14.64 --eye 5 --fov 16.2 --poses "$poses" --size 1920x1285 --utc 2008-06-12T00:52 --aod 0.07 \
  --trees --forest --rock --shrubs --materials analytic "$@" > "$OUT/raw/log.txt" 2>&1 || { echo "RENDER FAILED"; tail -3 "$OUT/raw/log.txt"; }
! grep "wgpu error" "$OUT/raw/log.txt" || exit 1
for p in "$OUT"/raw/*-shot-00000.ppm; do
  n=$(basename "$p" -shot-00000.ppm)
  python3 -c "from PIL import Image; Image.open('$p').save('$OUT/$n.jpg', quality=92)" && rm "$p" && echo "ok $n"
done
