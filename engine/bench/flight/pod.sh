#!/bin/bash
# On the pod, from the engine copy: pod.sh NAME. Builds the patched app and plays the clips, the Dive in its own process.
set -uo pipefail
. /workspace/env.sh; N=$1; export CARGO_TARGET_DIR=/root/target/flight CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-6}
OUT=${OUT:-/dev/shm/flight}/$N; mkdir -p "$OUT" /root/flight-bin; BIN=/root/flight-bin/stw-$N
if [ ! -x "$BIN" ]; then nice cargo build --release -p stw-app 2>&1 | grep -E '^(error|warning: unused)|-->|Finished|panicked' | tail -15; [ "${PIPESTATUS[0]}" = 0 ] || { echo "FAIL build"; exit 1; }; cp "$CARGO_TARGET_DIR/release/stw" "$BIN"; fi
F=bench/flight; export STW_FLIGHT_OUT=$OUT STW_FLIGHT_WARM=${WARM:-120}; s=$SECONDS; : > "$OUT/log.txt"
# The Dive clip has a process of its own: the conifer map is built in place on the first frame only, so after another
# clip it would start on the map of another place and trees would appear that a live flight does not make appear.
if [ -n "${CLIPS:-}" ]; then G=("$CLIPS"); else
  G=("walk=$F/walk.path.toml,0,501,3;tele=$F/tele.path.toml,0,501,3;olympus=$F/olympus.path.toml,0,501,3;drop=$F/drop.path.toml,0,1501,6" "dive=dive-orbit-to-valley-wgs84,2702,4278,6"); fi
for c in "${G[@]}"; do
  STW_FLIGHT=$c tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --size 1280x720 --clouds --clouds-profile valley-view --trees --grass --shrubs --rock --forest \
    --materials analytic --sky-vis --near-shadows --aod 0.05 --wb scene --response dorf --no-vignetting --taa on --utc 2012-06-25T21:00 ${EXTRA:-} >> "$OUT/log.txt" 2>&1 || { echo "FAIL run: $(tail -5 "$OUT/log.txt" | cut -c1-400)"; exit 1; }
done
echo "played in $((SECONDS - s)) s including the queue"; grep -E 'flight|validation|ERROR' "$OUT/log.txt" | cut -c1-300 | head
