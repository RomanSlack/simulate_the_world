#!/bin/bash
# Review set of the view-ridge lane: flying 50 to 800 m from the mountains, one process per place
# (bench/paths/view-ridge.path.toml), so the scene loads once.
# STW_REMOTE_WT=/root/wt tools/remote bench/view_ridge.sh OUT_DIR [extra stw flags...]
# One process per place: the conifer tree map stays at the old place for 480 frames after a jump
# of more than 700 m, so views farther apart than that must not share a process.
# VIEWS="air crest1" picks views; WARM (default 120); BIN another binary. Writes OUT_DIR/<name>.jpg.
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
if [ -z "${BIN:-}" ]; then
  cargo build --release -p stw-app 2>&1 | grep -E "^error" -A12
  [ "${PIPESTATUS[0]}" = 0 ] || { echo "BUILD FAILED"; exit 1; }
  # a copy: a later build must not swap the binary under a queued render
  BIN=/root/view-ridge-bin/$(basename "$OUT"); mkdir -p /root/view-ridge-bin; cp "$CARGO_TARGET_DIR/release/stw" "$BIN"
fi
declare -A F=([air]=0 [west]=200 [face]=400 [close]=600 [canyon]=800 [crest0]=1000 [crest1]=1100 [crest2]=1200)
VIEWS=${VIEWS:-air west close canyon crest0 crest1 crest2}
PLACES=("air west face close" "canyon" "crest0 crest1 crest2")
# The flags --stand turns on by itself, spelled out for a path.
STAND="--clouds-profile valley-view --forest --rock --taa on --near-shadows --sky-vis --aod 0.050 --response dorf --no-vignetting --wb scene"
# raw frames stay on the pod, outside the worktree, and nothing is deleted
RAW=/root/vr-dbg/raw-$(basename "$OUT")-$$; mkdir -p "$RAW"
: > "$OUT/log.txt"
for place in "${PLACES[@]}"; do
  shots=$(for v in $place; do [[ " $VIEWS " == *" $v "* ]] && printf '%s,' "${F[$v]}"; done)
  [ -n "$shots" ] || continue
  tools/gpu-lock --shared timeout "${LIMIT:-500}" "$BIN" --headless --no-hud --path bench/paths/view-ridge.path.toml --planet wgs84 \
    --shots "${shots%,}" --shots-dir "$RAW" --warm "${WARM:-120}" --size "${SIZE:-1920x1080}" --utc 2012-06-26T00:30 \
    --clouds --trees --grass --shrubs --materials analytic $STAND "$@" >> "$OUT/log.txt" 2>&1 || { echo "RENDER FAILED"; tail -3 "$OUT/log.txt"; }
done
! grep "wgpu error" "$OUT/log.txt" || exit 1
for v in $VIEWS; do
  p=$RAW/shot-$(printf %05d "${F[$v]}").ppm
  [ -e "$p" ] && python3 -c "from PIL import Image; Image.open('$p').save('$OUT/$v.jpg', quality=92)" && echo "ok $v"
done
