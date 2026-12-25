#!/bin/bash
# Stills of the oak brush in one process, so the scene loads once (bench/paths/shrubs.path.toml).
# On the pod: layers/shrubs/tools/stills.sh OUT_DIR "vv014 air low oak30 mid oakeye" [extra stw flags...]
# Builds first, unless BIN names a binary. WARM (default 120) frames per still.
set -uo pipefail
OUT=$(realpath -m "$1"); VIEWS=$2; shift 2; mkdir -p "$OUT/raw"
if [ -z "${BIN:-}" ]; then
  touch layers/shrubs/shaders/*.slang
  cargo build --release -p stw-app 2>&1 | grep -E "^ *(error|thread)" -A14
  [ "${PIPESTATUS[0]}" = 0 ] || { echo "BUILD FAILED"; exit 1; }
  # a copy: a later build must not swap the binary under a queued render
  mkdir -p /root/shrubs-bin; BIN=/root/shrubs-bin/$(basename "$OUT"); cp "$CARGO_TARGET_DIR/release/stw" "$BIN"
fi
declare -A F=([vv014]=0 [air]=200 [low]=400 [oak30]=600 [mid]=800 [oakeye]=1000)
shots=$(for v in $VIEWS; do printf '%s,' "${F[$v]}"; done)
# The flags --stand turns on by itself, spelled out for a path.
STAND="--clouds-profile valley-view --forest --rock --taa on --near-shadows --sky-vis --aod 0.070 --response dorf --no-vignetting --wb scene"
tools/gpu-lock --shared timeout "${LIMIT:-300}" "$BIN" --headless --no-hud --path bench/paths/shrubs.path.toml --planet wgs84 \
  --shots "${shots%,}" --shots-dir "$OUT/raw" --warm "${WARM:-120}" --size 1920x1285 --utc 2008-06-12T00:52 \
  --trees --shrubs --materials analytic $STAND "$@" > "$OUT/raw/log.txt" 2>&1 || { echo "RENDER FAILED"; tail -3 "$OUT/raw/log.txt"; }
! grep "wgpu error" "$OUT/raw/log.txt" || exit 1
for v in $VIEWS; do
  p=$OUT/raw/shot-$(printf %05d "${F[$v]}").ppm
  [ -e "$p" ] && python3 -c "from PIL import Image; Image.open('$p').save('$OUT/$v.jpg', quality=92)" && rm "$p" && echo "ok $v"
done
