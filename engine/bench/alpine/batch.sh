#!/bin/bash
# Render several bench/alpine views in one pod session: bench/alpine/batch.sh NAME VIEW[,VIEW...]... [-- extra stw flags]
# Views joined by commas (same lens and hour) share one run and one GPU slot.
# Outputs out/alpine/NAME/VIEW.jpg. One build, three renders at a time, shared GPU lock (no timing claims).
set -uo pipefail
NAME=$1; shift; VIEWS=(); while [ $# -gt 0 ] && [ "$1" != "--" ]; do VIEWS+=("$1"); shift; done; [ "${1:-}" = "--" ] && shift
cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A8
[ "${PIPESTATUS[0]}" = 0 ] || exit 1
par() { while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-3}" ]; do wait -n; done; }
one() {
  local v=$1; shift
  NOBUILD=1 bench/alpine/render.sh "$v" "out/alpine/$NAME/$v" "$@" || return
  python3 - "out/alpine/$NAME" "$v" <<'PY'
import os, sys
from PIL import Image
out, v = sys.argv[1:]
for k, x in enumerate(v.split(",")):
    f = f"{out}/{v}/shot-{2000 * k:05}.ppm"
    Image.open(f).save(f"{out}/{x}.jpg", quality=92); os.remove(f)
PY
}
for v in "${VIEWS[@]}"; do par; one "$v" "$@" & done; wait
