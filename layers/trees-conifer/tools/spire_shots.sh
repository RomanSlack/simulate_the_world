#!/bin/bash
# Live-engine stills for trees-conifer-0032 (distant conifer crowns as spires). Pod only:
#   tools/remote layers/trees-conifer/tools/spire_shots.sh OUT [EXTRA_FLAGS...]
# Views: vv014 (bench pose), blanche-golden (hero scene), owner view, and two close stand
# views of the Olympus west face at about 1.2 and 3 km (55 mm-like fov 16 deg).
set -euo pipefail
OUT=$(realpath -m ${1:?out dir}); shift
cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A8 || true
BIN=$CARGO_TARGET_DIR/release/stw
mkdir -p "$OUT"
COMMON=(--headless --no-hud --materials analytic --trees --forest --rock --shots 0 --warm ${WARM:-400})
shot() { # name, then stw flags
  local n=$1; shift
  mkdir -p "$OUT/$n"
  tools/gpu-lock --shared timeout -k 10 600 "$BIN" "${COMMON[@]}" --shots-dir "$OUT/$n" "$@" "${EXTRA[@]}" > "$OUT/$n/log.txt" 2>&1 || echo "$n failed"
}
EXTRA=("$@")
[ "${ONLY:-}" = "" -o "${ONLY:-}" = vv014 ] && bench/mountains/render.sh vv014 "$OUT/vv014" "$@"
[ "${ONLY:-}" = "" -o "${ONLY:-}" = blanche ] && shot blanche --scene blanche-golden --size 1920x1080
[ "${ONLY:-}" = "" -o "${ONLY:-}" = owner ] && shot owner --stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00 --size 1920x1080 --fov 40
# Olympus west face from the bench below (about 1.2 km and 3 km to the trees), afternoon sun.
[ "${ONLY:-}" = "" -o "${ONLY:-}" = near ] && shot near --stand 40.6560,-111.7950,95,8 --eye 30 --utc 2012-06-25T23:30 --size 1920x1080 --fov 16
[ "${ONLY:-}" = "" -o "${ONLY:-}" = mid ] && shot mid --stand 40.6600,-111.8150,95,6 --eye 30 --utc 2012-06-25T23:30 --size 1920x1080 --fov 16
true
