#!/bin/bash
# Render several bench/alpine views in one pod session: bench/alpine/batch.sh NAME VIEW... [-- extra stw flags]
# Outputs out/alpine/NAME/VIEW.jpg. One build, three renders at a time, shared GPU lock (no timing claims).
set -uo pipefail
NAME=$1; shift; VIEWS=(); while [ $# -gt 0 ] && [ "$1" != "--" ]; do VIEWS+=("$1"); shift; done; [ "${1:-}" = "--" ] && shift
cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A8
[ "${PIPESTATUS[0]}" = 0 ] || exit 1
par() { while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-3}" ]; do wait -n; done; }
one() {
  local v=$1; shift
  NOBUILD=1 bench/alpine/render.sh "$v" "out/alpine/$NAME/$v" "$@" || return
  python3 -c "from PIL import Image; Image.open('out/alpine/$NAME/$v/shot-00000.ppm').save('out/alpine/$NAME/$v.jpg', quality=92)" && rm -f "out/alpine/$NAME/$v/"*.ppm
}
for v in "${VIEWS[@]}"; do par; one "$v" "$@" & done; wait
