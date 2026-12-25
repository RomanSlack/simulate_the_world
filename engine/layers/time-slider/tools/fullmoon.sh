#!/bin/bash
# Lane hour-fullmoon: a low summer full Moon and a high winter Moon over snow, long exposure
# and eye. Runs on the pod: tools/remote layers/time-slider/tools/fullmoon.sh OUT_DIR [BIN]
# January 2027 has no snow field, so the winter view uses the measured 2013-01-23 snow at the
# most moonlit instant inside its 12 hours (2013-01-24 06:00 UTC).
set -uo pipefail
OUT=$(realpath -m "$1"); BIN=${2:-$CARGO_TARGET_DIR/release/stw}; mkdir -p "$OUT"
P=(--headless --no-hud --shots 0 --warm "${WARM:-120}" --clouds --trees --grass --shrubs --rock --forest --materials analytic --size 1280x720)
one() { # name, flags...
  local n=$1; shift; [[ -n "${ONLY:-}" && " $ONLY " != *" $n "* ]] && return
  mkdir -p "$OUT/$n"
  tools/gpu-lock --shared timeout 200 "$BIN" "${P[@]}" --stats "$OUT/$n.jsonl" --shots-dir "$OUT/$n" "$@" > "$OUT/$n.log" 2>&1 || { echo "FAIL $n: $(tail -2 "$OUT/$n.log" | cut -c1-300)"; return; }
  python3 - "$OUT" "$n" <<'PY'
import json, sys
from PIL import Image
o, n = sys.argv[1:]
im = Image.open(f"{o}/{n}/shot-00000.ppm").convert("RGB"); im.save(f"{o}/{n}.jpg", quality=92)
px = sorted(0.2126*r + 0.7152*g + 0.0722*b for r, g, b in im.resize((160, 90)).getdata())
r = json.loads(open(f"{o}/{n}.jsonl").read().strip().splitlines()[-1])
print(n, "luma p1 %.0f p50 %.0f p99 %.0f" % (px[144], px[7200], px[14256]), {k: r.get(k) for k in ("ev100", "e_sun_g", "e_sky_g", "moon_key", "wb")})
PY
  rm -f "$OUT/$n/"*.ppm
}
S=2026-07-29T06:00; W=2013-01-24T06:00; O=40.701214,-111.858794
one summer --stand 40.656,-111.835,92,11 --eye 10 --fov 30 --utc $S --shutter-max 15
one summer-eye --stand 40.656,-111.835,92,11 --eye 10 --fov 30 --utc $S --observer eye
one summer-moon --stand $O,160,18 --fov 50 --utc $S --shutter-max 15
one winter --stand $O,120,4 --fov 45 --utc $W --snow --shutter-max 15
one winter-eye --stand $O,120,4 --fov 45 --utc $W --snow --observer eye
one air --stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc $S --shutter-max 15
