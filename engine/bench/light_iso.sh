#!/bin/bash
# lighting isolation renders (lane light): OUT NAME [ENV=..] flags. Runs on the pod.
set -uo pipefail
OUT=$(realpath -m "$1"); n=$2; shift 2; mkdir -p "$OUT/raw/$n"
EV=(); while [[ "${1:-}" == *=* && "${1:-}" != --* ]]; do EV+=("$1"); shift; done
BIN=$CARGO_TARGET_DIR/release/stw
env "${EV[@]}" STW_NOOP=1 tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" "$@" > "$OUT/raw/$n/log.txt" 2>&1 || { echo "FAIL $n"; tail -3 "$OUT/raw/$n/log.txt"; exit 1; }
python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && rm -f "$OUT/raw/$n/"*.ppm && echo "ok $n"
