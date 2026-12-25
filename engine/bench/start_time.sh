#!/bin/bash
# Time from launch to the first picture: the engine's own timeline (stw_render_core::start), for a
# start with an empty driver shader cache and for the next ones. Shared GPU, so indicative.
#   tools/remote bench/start_time.sh OUT_DIR [extra stw flags...]
# RUNS="cold warm warm" by default; VIEW=owner|air.
set -euo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
case ${VIEW:-owner} in
  owner) pose=(--stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00);;
  air) pose=(--stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30);;
esac
# A cold start gets a new, empty cache folder, which the next warm ones share. Nothing is deleted.
export __GL_SHADER_DISK_CACHE_PATH=${GL_CACHE:-$OUT/gl}
mkdir -p "$__GL_SHADER_DISK_CACHE_PATH"
n=0
for run in ${RUNS:-cold warm warm}; do
  n=$((n + 1))
  [ "$run" = warm ] || export __GL_SHADER_DISK_CACHE_PATH=$(mktemp -d "$OUT/gl-XXXX")
  tools/gpu-lock --shared timeout "${LIMIT:-200}" "$CARGO_TARGET_DIR/release/stw" --headless --no-hud --shots 0 --shots-dir "$OUT/$n" --warm "${WARM:-125}" \
    "${pose[@]}" --clouds --trees --grass --shrubs --rock --forest --materials analytic "$@" > "$OUT/$n.log" 2>&1 || tail -3 "$OUT/$n.log"
  echo "== $run: $(grep -h 'stw: start' "$OUT/$n.log")"
done
nproc; uptime
