#!/bin/bash
# Valley-floor review poses (runs on the pod via tools/remote): builds, then renders in parallel.
# Usage: bench/valley_floor.sh OUT_DIR [names...]   env: WARM (120), FLAGS (extra stw flags)
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
if [ -z "${NOBUILD:-}" ]; then
  # the build's own exit code: with pipefail, "cargo | grep && exit" went on with the old binary after an error
  LOG=$(cargo build --release -p stw-app 2>&1) || { grep -E "^error|slangc failed|error\[|error:|-->" -A6 <<< "$LOG"; exit 1; }
fi
BIN=$CARGO_TARGET_DIR/release/stw
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
BARE="--trees --shrubs --rock --forest --materials analytic"
P=40.701214,-111.858794
# Every lane starts at once when a timing run ends: wait (40 s at most) for 6 GB free.
ROOM='sleep $((RANDOM % 6)); for k in $(seq 20); do [ "$(nvidia-smi --query-gpu=memory.free --format=csv,noheader,nounits)" -gt 6000 ] && break; sleep 2; done; "$@"'
one() {
  local n=$1; shift; mkdir -p "$OUT/raw/$n"
  local try
  for try in 1 2 3; do
    tools/gpu-lock --shared bash -c "$ROOM" _ timeout 220 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" "$@" ${FLAGS:-} > "$OUT/raw/$n/log.txt" 2>&1 \
      || grep -q "Out of Memory\|wgpu error" "$OUT/raw/$n/log.txt" || { echo "FAIL $n: $(tail -3 "$OUT/raw/$n/log.txt" | tr '\n' ' ' | cut -c1-400)"; return; }
    # a full GPU gives a black frame or an error: try again
    grep -q "Out of Memory\|wgpu error" "$OUT/raw/$n/log.txt" || break
    cp "$OUT/raw/$n/log.txt" "$OUT/raw/$n/fail$try.txt"
    [ "$try" = 3 ] && { echo "FAIL $n: $(grep -m1 'Out of Memory\|wgpu error' "$OUT/raw/$n/log.txt")"; rm -f "$OUT/raw/$n/"*.ppm; return; }
    sleep 8
  done
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && rm -f "$OUT/raw/$n/"*.ppm && echo "ok $n"
}
photo() {
  python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$1'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s --aod %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'],v['aod550']))"
}
view() {
  case $1 in
    vv001) one $1 $(photo vv001) $BARE;;
    vv009) one $1 $(photo vv009) $BARE;;
    vv001g) one $1 $(photo vv001) $BARE --grass;;
    vv009g) one $1 $(photo vv009) $BARE --grass;;
    owner) one $1 --stand $P,156,2 --utc 2012-06-25T21:00 $FULL;;
    ownertele) one $1 --stand $P,156,-1 --fov 12 --utc 2012-06-25T21:00 $BARE --grass;;
    lowsun) one $1 --stand $P,120,4 --utc 2012-06-26T01:45 $FULL;;
    air) one $1 --stand $P,250,-12 --eye 150 --fov 45 --utc 2012-06-25T21:00 $BARE --grass;;
    olympus-air) one $1 --stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30 $FULL;;
    vv014) one $1 $(photo vv014) $BARE;;
    valley-trees) one $1 --stand $P,200,1 --fov 15 --utc 2012-06-25T21:00 $FULL;;
  esac
}
for v in "${@:-vv001 vv009}"; do for w in $v; do
  while [ "$(jobs -rp | wc -l)" -ge 2 ]; do wait -n; done; view "$w" & done; done
wait
