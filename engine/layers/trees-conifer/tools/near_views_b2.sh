#!/bin/bash
# Close conifer views in one process (bench/paths/conifer-near-b2.path.toml), so the scene loads once.
# On the pod: near_views_b2.sh OUT_DIR [stw flags...]; VIEWS="stand floor" picks, WARM, BIN, UTC, SIZE.
# SHRUBS= leaves the brush out, which hides the crowns at the stand poses.
# Another path: PATHF=bench/paths/conifer-handover.path.toml VIEWS="0 100 200" (frame numbers).
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
RAW=/root/raw/conifer-near-b2/$(basename "$OUT"); mkdir -p "$RAW" # outside the synced worktree
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
declare -A F=([stand]=0 [floor]=100 [stand180]=200 [bark]=300 [slope]=400 [edge]=500 [down]=600 [tree]=700 [group]=800 [band]=900)
VIEWS=${VIEWS:-stand floor stand180 bark slope edge down}
shots=$(for v in $VIEWS; do printf '%s,' "${F[$v]:-$v}"; done)
# The flags --stand turns on by itself, spelled out for a path.
STAND="--clouds-profile valley-view --forest --rock --taa on --near-shadows --sky-vis --aod 0.050 --response dorf --no-vignetting --wb scene"
tools/gpu-lock --shared timeout "${LIMIT:-500}" "$BIN" --headless --no-hud --path "${PATHF:-bench/paths/conifer-near-b2.path.toml}" --planet wgs84 \
  --shots "${shots%,}" --shots-dir "$RAW" --warm "${WARM:-100}" --size "${SIZE:-1920x1080}" --utc "${UTC:-2012-06-26T00:45}" \
  --clouds --trees --grass ${SHRUBS---shrubs} --materials analytic $STAND "$@" > "$OUT/log.txt" 2>&1 || { echo "RENDER FAILED"; tail -5 "$OUT/log.txt" | cut -c1-600; }
! grep "wgpu error" "$OUT/log.txt" || exit 1
for v in $VIEWS; do
  p=$RAW/shot-$(printf %05d "${F[$v]:-$v}").ppm
  [ -e "$p" ] && python3 -c "from PIL import Image; Image.open('$p').save('$OUT/$v.jpg', quality=93)" && echo "ok $v"
done
