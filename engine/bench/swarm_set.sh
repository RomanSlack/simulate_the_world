#!/bin/bash
# Fixed review set for the swarm: the same live-engine views before and after every merge.
# Runs on the pod: STW_REMOTE_WT=/root/wt tools/remote bench/swarm_set.sh OUT_DIR [extra stw flags...]
# Three renders at a time, shared GPU lock, no timing claims. Writes OUT_DIR/<name>.jpg.
# A failed view is retried once (out of VRAM when many lanes render), leaves no old image
# behind, and makes the script exit 1.
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
BIN=$CARGO_TARGET_DIR/release/stw
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
one() { # name, flags...
  local n=$1; shift; mkdir -p "$OUT/raw/$n"; rm -f "$OUT/$n.jpg"
  local run=(tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-400}" "$@")
  "${run[@]}" > "$OUT/raw/$n/log.txt" 2>&1 || { sleep "${RETRY_S:-15}"; "${run[@]}" > "$OUT/raw/$n/log.txt" 2>&1; } \
    || { echo "FAIL $n: $(tail -2 "$OUT/raw/$n/log.txt" | tr '\n' ' ' | cut -c1-300)"; return; }
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=90)" && rm -f "$OUT/raw/$n/"*.ppm && echo "ok $n"
}
photo() { # solved photo pose from bench/mountains/views.json
  local v=$1; shift
  one "$v" $(python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$v'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))") \
    --materials analytic --trees --forest --rock --shrubs "$@"
}
P=40.701214,-111.858794
par() { while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-3}" ]; do wait -n; done; }
par; photo vv001 "$@" &
par; photo vv009 "$@" &
par; photo vv014 "$@" &
par; one owner --stand $P,156,2 --utc 2012-06-25T21:00 $FULL "$@" &
par; one owner-ground --stand $P,156,-35 --utc 2012-06-25T21:00 $FULL "$@" &
par; one home-above --stand $P,156,-32 --eye 22 --fov 60 --utc 2012-06-25T21:00 $FULL "$@" & # shows rings where one plant drawer hands over to the next
par; one owner-lowsun --stand $P,120,4 --utc 2012-06-26T01:45 $FULL "$@" &
par; one valley-trees --stand $P,200,1 --fov 15 --utc 2012-06-25T21:00 $FULL "$@" &
par; one olympus-air --stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30 $FULL "$@" &
par; one blanche --scene blanche-golden $FULL "$@" &
par; one snow --scene fresh-snow $FULL "$@" &
wait
for n in vv001 vv009 vv014 owner owner-ground home-above owner-lowsun valley-trees olympus-air blanche snow; do
  [ -f "$OUT/$n.jpg" ] || { echo "missing: $n"; bad=1; }
done
grep -h '^stw: WARNING' "$OUT"/raw/*/log.txt | sort -u  # missing page sets: not the ground you meant to judge
exit "${bad:-0}"
