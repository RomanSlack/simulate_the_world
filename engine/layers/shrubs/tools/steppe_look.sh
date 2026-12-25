#!/bin/bash
# Look loop for the steppe shrubs (pod, via tools/remote): all stills in one process, one scene load.
# Usage: layers/shrubs/tools/steppe_look.sh OUT [extra stw flags]. Env: VIEWS "s1 s2", BIN (another binary; else it
# builds), UTC, WARM (120), CLOUDS=1 (off by default: a cloud shadow over the pose hides the plants' sun side).
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
if [ -z "${BIN:-}" ]; then
  touch layers/shrubs/shaders/*.slang layers/shrubs/build.rs
  CARGO_BUILD_JOBS=${JOBS:-4} cargo build --release -p stw-app > /tmp/sage_build.log 2>&1 || { grep -E "^ *(error|thread)" -A14 /tmp/sage_build.log | head -120; exit 1; }
  # a copy: a later build must not swap the binary under a queued render
  BIN=/root/sage-bin/$(basename "$OUT"); mkdir -p /root/sage-bin; cp "$CARGO_TARGET_DIR/release/stw" "$BIN"
fi
declare -A F=([s0]=0 [s1]=200 [s2]=400 [s3]=600 [s4]=800 [vv009]=1000)
VIEWS=${VIEWS:-s0 s1 s2 s3 s4 vv009}
shots=$(for v in $VIEWS; do printf '%s,' "${F[$v]}"; done)
STAND="--clouds-profile valley-view --forest --rock --taa on --near-shadows --sky-vis --aod 0.050 --response dorf --no-vignetting --wb scene"
tools/gpu-lock --shared timeout "${LIMIT:-400}" "$BIN" --headless --no-hud --path bench/paths/steppe.path.toml --planet wgs84 \
  --shots "${shots%,}" --shots-dir "$OUT/raw" --warm "${WARM:-120}" --size 1920x1080 --utc "${UTC:-2012-06-25T21:00}" \
  ${CLOUDS:+--clouds} --trees --grass --shrubs --materials analytic $STAND "$@" > "$OUT/log.txt" 2>&1 || { echo "RENDER FAILED"; tail -3 "$OUT/log.txt" | cut -c1-300; }
! grep "wgpu error" "$OUT/log.txt" || exit 1
grep "shrubs.steppe:.*placed" "$OUT/log.txt"
for v in $VIEWS; do
  p=$OUT/raw/shot-$(printf %05d "${F[$v]}").ppm
  [ -e "$p" ] && python3 -c "from PIL import Image; Image.open('$p').save('$OUT/$v.jpg', quality=93)" && rm "$p" && echo "ok $v"
done
