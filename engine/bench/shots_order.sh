#!/bin/bash
# A still must not depend on the stills rendered before it: renders frame B of the Dive alone and
# after frame A (`--shots A,B`), and fails if the two images of B differ by more than run-to-run
# noise. Runs on the pod: tools/remote bench/shots_order.sh OUT_DIR [A] [B] [extra stw flags...]
set -euo pipefail
OUT=$(realpath -m "$1"); A=${2:-0}; B=${3:-4000}; shift $(( $# < 3 ? $# : 3 ))
BIN=$CARGO_TARGET_DIR/release/stw
r() { mkdir -p "$OUT/$1"; tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --size 640x360 --warm 48 --clouds --shots-dir "$OUT/$1" --shots "$2" "${@:3}" > "$OUT/$1/log.txt" 2>&1; }
r alone "$B" "$@"; r again "$B" "$@"; r after "$A,$B" "$@"
python3 - "$OUT" "$B" <<'PY'
import sys
import numpy as np
from PIL import Image
out, b = sys.argv[1], int(sys.argv[2])
im = {k: np.asarray(Image.open(f"{out}/{k}/shot-{b:05d}.ppm")).astype(float) for k in ("alone", "again", "after")}
noise = np.abs(im["alone"] - im["again"]).mean()
order = np.abs(im["alone"] - im["after"]).mean()
print(f"mean level difference: same command twice {noise:.3f}, after another shot {order:.3f}")
sys.exit(order > 2 * noise + 0.5)
PY
