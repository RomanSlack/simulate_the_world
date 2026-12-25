#!/bin/bash
# Twilight and night stills through the live engine, several instants per process, from the pod:
#   STW_REMOTE_WT=/root/wt tools/remote layers/time-slider/tools/night_series.sh OUT SET [stw flags...]
# Give OUT outside the synced tree (/root/night_out/x): the next tools/remote deletes files in it.
# STW_BIN renders with another build.
# SET: dusk (owner pose toward the mountains), dusk-w (toward the sunset), moon, stars, or any
# "NAME|UTC UTC ...|stw pose flags". Builds first. One jpg per instant plus OUT/SET.tsv (sun elevation,
# ground light, exposure, mean display colour of sky and ground bands).
set -uo pipefail
OUT=$(realpath -m "$1"); SET=$2; shift 2; mkdir -p "$OUT"
export CARGO_TARGET_DIR=${NIGHT_TARGET:-/root/target/night-x} CARGO_BUILD_JOBS=4
[ "${NOBUILD:-0}" = 1 ] || cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A12 || [ "${PIPESTATUS[0]}" = 0 ] || exit 1
P=40.701214,-111.858794
D=2012-06-26T
EVE="02:45 02:55 03:03 03:08 03:14 03:20 03:27 03:34 03:42 03:50 04:00 04:10 04:25 04:45"
case "$SET" in
  dusk) T=""; for t in $EVE; do T+="$D$t "; done; F="--stand $P,140,6 --fov 45" ;;
  dusk-w) T=""; for t in $EVE; do T+="$D$t "; done; F="--stand $P,300,8 --fov 55" ;;
  moon) T="2026-10-02T06:00 2026-10-02T08:00 2026-10-02T10:00"; F="--stand $P,140,6 --fov 45" ;;
  stars) T="2012-06-26T07:30"; F="--stand $P,156,22 --fov 60" ;;
  *) IFS='|' read -r SET T F <<< "$SET" ;;
esac
SIZE=${SIZE:-960x540}
# One process holds every instant in turn (--time-lapse over the span, held frames), so the world
# loads once and the eye of the camera adapts from each to the next as in a live evening.
D0="$OUT/raw/$SET"; mkdir -p "$D0"
read -r UTC LAPSE SHOTS <<< "$(python3 - $T <<'PY'
import sys
from datetime import datetime as D
t = sorted(D.fromisoformat(x) for x in sys.argv[1:]); a, b = t[0], t[-1]
if a == b: print(sys.argv[1], "-", 0); sys.exit()
def frame(x):
    y = (x - a) / (b - a); lo, hi = 0.0, 1.0
    for _ in range(50):
        m = (lo + hi) / 2; lo, hi = (m, hi) if m + m*m*(1-m) < y else (lo, m)
    return round(lo * 900)
print(a.strftime("%Y-%m-%dT%H:%M"), b.strftime("%Y-%m-%dT%H:%M") + ",9", ",".join(str(frame(x)) for x in t))
PY
)"
L=(); [ "$LAPSE" = - ] || L=(--time-lapse "$LAPSE")
for try in 1 2 3 4; do  # the shared GPU runs out of memory now and then
  tools/gpu-lock --shared timeout 300 "${STW_BIN:-$CARGO_TARGET_DIR/release/stw}" --headless --no-hud --shots "$SHOTS" "${L[@]}" --utc "$UTC" --warm "${WARM:-120}" --size "$SIZE" \
    ${CLOUDS---clouds} --trees --grass --shrubs --rock --forest --materials analytic $F --shots-dir "$D0" "$@" > "$D0/log.txt" 2>&1 && break
  tail -2 "$D0/log.txt" | cut -c1-200; sleep $((RANDOM % 10 + 5))
done
python3 - "$OUT" "$SET" $(echo $T | tr ' ' '\n' | sort) <<'PY'
import sys, re
from PIL import Image, ImageDraw
import numpy as np
o, s, *t = sys.argv[1:]
log = open(f"{o}/raw/{s}/log.txt").read()
light = re.findall(r"stw: shot (\d+) .*?ev100 (\S+?)\)\nstw: light e_sun (\S+) e_sky (\S+) .*?sun_el (\S+) deg, pre_exposure (\S+?), wb \[(.*?)\]", log)
ims, rows = [], []
for u, (f, ev, es, ek, el, pre, wb) in zip(t, light):
    im = Image.open(f"{o}/raw/{s}/shot-{int(f):05}.ppm"); n = f"{s}-{u[5:10]}-{u[11:13]}{u[14:16]}"
    im.save(f"{o}/{n}.jpg", quality=92)
    a = np.asarray(im).astype(float); h = a.shape[0]
    band = lambda y0, y1: "/".join(f"{v:.0f}" for v in np.median(a[int(y0*h):int(y1*h)].reshape(-1, 3), 0))
    rows.append("\t".join([n, "el " + el, "sun " + es, "sky " + ek, "ev " + ev, "wb " + "/".join(f"{float(x):.2f}" for x in wb.split(",")), "top " + band(0, .1), "low " + band(.35, .45), "gnd " + band(.85, 1.)]))
    m = im.resize((480, 270)); ImageDraw.Draw(m).text((6, 5), f"{u[11:]} sun {el}", fill=(255, 255, 0)); ims.append(m)
open(f"{o}/{s}.tsv", "w").write("\n".join(rows) + "\n"); print("\n".join(rows))
S = Image.new("RGB", (480 * min(4, len(ims)), 270 * -(-len(ims) // 4)))
for i, m in enumerate(ims): S.paste(m, (480 * (i % 4), 270 * (i // 4)))
S.save(f"{o}/{s}-sheet.jpg", quality=92)
PY
rm -f "$D0"/*.ppm
