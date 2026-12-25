#!/bin/bash
# The alpine basin scorecard (from the repo root): bench/alpine/run.sh NAME VIEW... [-- extra stw flags]
# Renders every VIEW at its solved pose and time on the pod in one session (batch.sh via tools/remote,
# target dir on the pod's root overlay: /workspace is nearly full), then scores locally:
# out/alpine/NAME/VIEW.jpg, VIEW.json and VIEW-sheet.jpg. Views without a "photo" (showcase) are rendered, not scored.
set -euo pipefail
NAME=$1; shift
PY=${STW_PY:-/data/stw/.venv/bin/python}
VIEWS=(); for a in "$@"; do [ "$a" = "--" ] && break; VIEWS+=("$a"); done
[ -n "${SCOREONLY:-}" ] || tools/remote env CARGO_TARGET_DIR=${POD_TARGET:-/root/target/alpine} bench/alpine/batch.sh "$NAME" "$@"
for v in $(tr , " " <<< "${VIEWS[@]}"); do
  has=$($PY -c "import json,sys;print('photo' in json.load(open('bench/alpine/views.json'))[sys.argv[1]])" "$v")
  [ "$has" = True ] || continue
  [ -f "/data/stw/derived/bench/alpine/${v}_geom.npz" ] || nice -n 19 $PY bench/alpine/geom.py "$v"
  nice -n 19 $PY bench/alpine/score.py "$v" "out/alpine/$NAME/$v.jpg" --out "out/alpine/$NAME/$v.json" --sheet "out/alpine/$NAME/$v-sheet.jpg"
done
