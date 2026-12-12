#!/bin/bash
# N live-engine stills of a bench/mountains view with the same command, then holes.py over all
# of them (the vv009 black-line regression is run-to-run: 4 of 7 renders showed it on
# 2026-12-12, so one render proves little). Runs on the pod via tools/remote.
#   bench/mountains/holes.sh VIEW N OUT_DIR [extra stw flags...]
set -euo pipefail
V=$1; N=$2; OUT=$(realpath -m $3); shift 3
renders=()
for k in $(seq 1 "$N"); do
  bash bench/mountains/render.sh "$V" "$OUT/run$k" "$@" > /dev/null
  renders+=("$OUT/run$k/shot-00000.ppm")
done
python3 bench/mountains/holes.py "$V" "${renders[@]}" --json "$OUT/holes.json"
