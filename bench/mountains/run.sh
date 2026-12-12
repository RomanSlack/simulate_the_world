#!/bin/bash
# The valley mountain scorecard in one command (from the repo root):
#   bench/mountains/run.sh VIEW [NAME] [extra stw flags...]     e.g. bench/mountains/run.sh vv009 main
# Renders the live engine at VIEW's solved pose and time on the pod (tools/remote), then scores
# it locally against the photo on the mountain region and writes out/mountains/NAME/VIEW.{json,jpg}.
# PAIRS=1 also dumps the debug views and saves the pair to $STW_DATA/refs/pairs/VIEW (pairs.py).
set -euo pipefail
V=$1; NAME=${2:-run}; shift $(( $# >= 2 ? 2 : 1 ))
OUT=out/mountains/$NAME/$V
PY=${STW_PY:-/data/stw/.venv/bin/python}
tools/remote env PAIRS=${PAIRS:-0} bench/mountains/render.sh "$V" "$OUT" "$@"
[ -f "/data/stw/derived/bench/mountains/${V}_dist.npy" ] || nice -n 19 $PY bench/mountains/dist.py "$V"
$PY bench/mountains/score.py "$V" "$OUT/shot-00000.ppm" --out "out/mountains/$NAME/$V.json" --sheet "out/mountains/$NAME/$V.jpg"
[ "${PAIRS:-0}" = 1 ] && $PY bench/mountains/pairs.py "$V" "$OUT"
true
