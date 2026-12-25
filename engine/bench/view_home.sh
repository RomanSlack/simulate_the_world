#!/bin/bash
# The owner's standing view, seen as one photograph (view-home). Runs on the pod, JOBS renders at a time (1).
#   STW_REMOTE_WT=/root/wt tools/remote bench/view_home.sh OUT_DIR "owner ground low ring" [stw flags...]
# BIN picks another build, WARM the settle frames, HEADINGS the stops of the circle. Writes OUT_DIR/<name>.jpg.
set -uo pipefail
OUT=$(realpath -m "$1"); VIEWS=$2; shift 2; mkdir -p "$OUT/raw"
[ -e $STW_DATA/derived/terrain/v4 ] || export STW_DATA=/root/vh-data
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}; P=40.701214,-111.858794
FULL=${FULL:-"--clouds --trees --grass --shrubs --rock --forest --materials analytic"}
NOON=2012-06-25T21:00; LOW=2012-06-26T01:45
one() {
  local n=$1; shift; mkdir -p "$OUT/raw/$n"
  tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" $FULL "$@" > "$OUT/raw/$n/log.txt" 2>&1
  grep -q "wgpu error" "$OUT/raw/$n/log.txt" && { echo "FAIL (wgpu) $n"; return; }
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" 2>/dev/null \
    && echo "ok $n" || echo "FAIL $n: $(tail -3 "$OUT/raw/$n/log.txt" | tr '\n' ' ' | cut -c1-400)"
}
par() { while [ "$(jobs -rp | wc -l)" -ge ${JOBS:-1} ]; do wait -n; done; }
for v in $VIEWS; do case $v in
  owner)  par; one owner --stand $P,156,2 --utc $NOON "$@" & ;;
  ground) par; one ground --stand $P,156,-35 --utc $NOON "$@" & ;;
  low)    par; one low --stand $P,120,4 --utc $LOW "$@" & ;;
  trees)  par; one trees --stand $P,200,1 --fov 15 --utc $NOON "$@" & ;; # valley-trees: the tele look across every hand-over
  above)  par; one above --stand $P,156,-32 --eye 22 --fov 60 --utc $NOON "$@" & ;; # rings where one plant drawer hands over to the next
  up)     par; one up --stand $P,156,89 --fov 100 --utc $NOON "$@" & ;; # the sky that lights the ground
  vv009)  par; FULL="--trees --forest --rock --shrubs --materials analytic" one vv009 $(python3 -c "import json;v=json.load(open('bench/mountains/views.json'))['vv009'];p=v['pose'];W,H=v['size'];print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))") "$@" & ;;
  t[0-9]*) par; one $v --stand $P,156,2 --utc 2012-06-25T${v:1:2}:${v:3:2} "$@" & ;; # another minute: t2110
  ring)   for h in ${HEADINGS:-0 60 120 180 240 300}; do par; one ring$h --stand $P,$h,2 --utc $NOON "$@" & done ;;
esac; done
wait
