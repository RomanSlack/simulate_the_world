#!/bin/bash
# View owner of photo pose vv001: the finished picture with every plant layer on (runs on the pod).
#   STW_REMOTE_WT=/root/wt tools/remote bench/view_valley.sh OUT_DIR "VIEW ..." [extra stw flags...]
# Views: vv001 (photo pose), steppe (its natural foreground), wide (same spot, phone lens), vv014, owner,
# owner-lowsun, valley-trees, snow (as in swarm_set.sh).
# Builds and keeps a copy of the binary in /root/view-valley-bin/<OUT name>, unless BUILD=0; NAMES="a b"
# renders those kept binaries instead (before and after under one GPU lock). One process per view.
set -uo pipefail
OUT=$(realpath -m "$1"); VIEWS=$2; KEEP=/root/view-valley-bin; mkdir -p "$OUT" "$KEEP"
export STW_TERRAIN_PAGES=${STW_TERRAIN_PAGES:-$STW_DATA/derived/terrain/v4}
if [ "${LOCKED:-0}" = 0 ]; then
  if [ "${BUILD:-1}" = 1 ]; then
    cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning: unused)|panicked|Finished" -A8
    [ "${PIPESTATUS[0]}" = 0 ] || { echo "BUILD FAILED"; exit 1; }
    cp "$CARGO_TARGET_DIR/release/stw" "$KEEP/$(basename "$OUT")"
  fi
  [ "$VIEWS" = none ] || LOCKED=1 exec tools/gpu-lock --shared "$0" "$@"
  exit 0
fi
shift 2
one() { # name, flags...
  local n=$1 b; shift
  for b in ${NAMES:-$(basename "$OUT")}; do
    local d=$OUT; [ -z "${NAMES:-}" ] || d=$OUT/$b
    mkdir -p "$d/raw/$n"
    timeout 240 "$KEEP/$b" --headless --no-hud --shots 0 --shots-dir "$d/raw/$n" --warm "${WARM:-120}" \
      --materials analytic --trees --forest --rock --shrubs --grass "$@" > "$d/raw/$n/log.txt" 2>&1
    if [ -f "$d/raw/$n/shot-00000.ppm" ] && ! grep -q "wgpu error" "$d/raw/$n/log.txt"; then
      python3 -c "from PIL import Image; Image.open('$d/raw/$n/shot-00000.ppm').save('$d/$n.jpg', quality=93)" && rm -f "$d/raw/$n/"*.ppm && echo "ok $b $n"
    else
      echo "FAIL $b $n: $(tail -3 "$d/raw/$n/log.txt" | tr '\n' ' ' | cut -c1-500)"
    fi
  done
}
pose() { python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$1'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))"; }
for v in $VIEWS; do
  case $v in
    # vv001's line of sight from 170 m closer (2015 solve is good to about 50 m): short sagebrush
    # steppe instead of the 1.6 m wildrye of the greasewood flat, so the mountain is in view.
    steppe) one steppe $(pose vv001 | sed 's/--stand [^ ]*/--stand 40.605266,-111.933075,69.551,-0.1/') "$@" ;;
    vv*) one "$v" $(pose "$v") "$@" ;;
    wide) one wide --stand 40.605266,-111.933075,69.551,1 --fov 40 --utc 2015-07-05T23:21:50 --aod "$(pose vv001 | sed 's/.*--aod //')" "$@" ;;
    owner) one owner --stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00 --clouds "$@" ;;
    owner-lowsun) one owner-lowsun --stand 40.701214,-111.858794,120,4 --utc 2012-06-26T01:45 --clouds "$@" ;;
    valley-trees) one valley-trees --stand 40.701214,-111.858794,200,1 --fov 15 --utc 2012-06-25T21:00 --clouds "$@" ;;
    snow) one snow --scene fresh-snow --clouds "$@" ;;
  esac
done
