#!/bin/bash
# lane goldenhour: low sun stills in one process (bench/paths/golden.path.toml), on the pod.
# BIN=copy/of/stw bench/golden.sh OUT_DIR "views" [stw flags]; WARM (60), UTC, LIMIT, CLOUDS= for a clear sky, RESPONSE (dorf). Writes OUT_DIR/<name>.jpg.
# Sun on 2012-06-26 at home (UTC): 02:20 is 6.2 deg up, sunset about 03:02, azimuth 295 to 301.
set -uo pipefail
cd "$(dirname "$0")/.."
OUT=$(realpath -m "$1"); VIEWS=$2; shift 2; mkdir -p "$OUT"
declare -A F=([sun]=0 [away]=200 [side]=400 [creek]=600 [olympus]=800 [edge]=1000 [tip]=1200)
shots=$(for v in $VIEWS; do printf '%s,' "${F[$v]}"; done)
# The flags --stand turns on by itself, spelled out for a path.
STAND="${CLOUDS+} ${CLOUDS---clouds-profile valley-view} --taa on --near-shadows --sky-vis --aod 0.050 --response ${RESPONSE:-dorf} --no-vignetting --wb scene"
tools/gpu-lock --shared timeout "${LIMIT:-600}" "$BIN" --headless --no-hud --path bench/paths/golden.path.toml --planet wgs84 \
  --shots "${shots%,}" --shots-dir "$OUT/raw" --warm "${WARM:-60}" --size 1920x1080 --utc "${UTC:-2012-06-26T02:20}" \
  ${CLOUDS---clouds} --trees --grass --shrubs --rock --forest --materials analytic $STAND "$@" > "$OUT/log.txt" 2>&1 || { echo "RENDER FAILED"; tail -5 "$OUT/log.txt" | cut -c1-300; }
! grep "wgpu error" "$OUT/log.txt" || exit 1
for v in $VIEWS; do
  p=$OUT/raw/shot-$(printf %05d "${F[$v]}").ppm
  [ -e "$p" ] && python3 -c "from PIL import Image; Image.open('$p').save('$OUT/$v.jpg', quality=92)" && rm "$p" && echo "ok $v"
done
