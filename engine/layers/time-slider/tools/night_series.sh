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
[ "${NOBUILD:-0}" = 1 ] || cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A12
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
one() {
  local u=$1; shift; local n="$SET-${u:5:5}-${u:11:2}${u:14:2}"; local d="$OUT/raw/$n"; mkdir -p "$d"
  tools/gpu-lock --shared timeout 200 "${STW_BIN:-$CARGO_TARGET_DIR/release/stw}" --headless --no-hud --shots 0 --warm "${WARM:-120}" --size "$SIZE" \
    --clouds --trees --grass --shrubs --rock --forest --materials analytic $F --utc "$u" --shots-dir "$d" "$@" > "$d/log.txt" 2>&1 \
    || { echo "FAIL $n: $(tail -2 "$d/log.txt" | tr '\n' ' ' | cut -c1-300)"; return; }
  python3 - "$d" "$OUT/$n.jpg" "$n" <<'PY'
import sys, re
from PIL import Image
import numpy as np
d, o, n = sys.argv[1:]
im = Image.open(d + "/shot-00000.ppm"); im.save(o, quality=92)
a = np.asarray(im).astype(float); h = a.shape[0]
log = open(d + "/log.txt").read()
g = lambda p: (re.findall(p, log) or ["?"])[-1]
band = lambda y0, y1: "/".join(f"{v:.0f}" for v in np.median(a[int(y0*h):int(y1*h)].reshape(-1, 3), 0))
print("\t".join([n, "el " + g(r"sun_el (\S+)"), "sun " + g(r"e_sun (\S+)"), "sky " + g(r"e_sky (\S+)"), "ev " + g(r"ev100 (\S+?)\)"), "pre " + g(r"pre_exposure (\S+?),"),
  "wb " + g(r"wb (\[.*?\])"), "top " + band(0, .1), "low " + band(.35, .45), "gnd " + band(.85, 1.)]))
PY
  rm -f "$d"/*.ppm
}
for u in $T; do
  while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-4}" ]; do wait -n; done
  one "$u" "$@" &
done > >(tee "$OUT/$SET.tsv.part") 2>&1
wait; sleep 1; sort "$OUT/$SET.tsv.part" > "$OUT/$SET.tsv"; rm -f "$OUT/$SET.tsv.part"
python3 - "$OUT" "$SET" <<'PY'
import sys, glob
from PIL import Image, ImageDraw
o, s = sys.argv[1:]
f = sorted(glob.glob(f"{o}/{s}-[0-9][0-9]-*.jpg"))
if len(f) > 1:
    ims = [Image.open(x).resize((480, 270)) for x in f]; c = 4; r = -(-len(ims)//c)
    S = Image.new("RGB", (480*c, 270*r))
    for i, m in enumerate(ims):
        ImageDraw.Draw(m).text((6, 5), f[i].rsplit("/", 1)[1][:-4], fill=(255, 255, 0)); S.paste(m, (480*(i % c), 270*(i//c)))
    S.save(f"{o}/{s}-sheet.png")
PY
