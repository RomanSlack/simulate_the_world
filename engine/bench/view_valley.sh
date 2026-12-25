#!/bin/bash
# View owner of photo pose vv001: the finished picture with every plant layer on (runs on the pod).
#   STW_REMOTE_WT=/root/wt tools/remote bench/view_valley.sh OUT_DIR "VIEW ..." [extra stw flags...]
# Views: vv001 (photo pose), steppe (its natural foreground), wide (same spot, phone lens), vv014, owner. BUILD=1 builds first.
set -uo pipefail
OUT=$(realpath -m "$1"); VIEWS=$2; shift 2; mkdir -p "$OUT"
[ "${BUILD:-1}" = 1 ] && { cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning: unused)|panicked|Finished" -A8 || true; }
if [ -z "${BIN:-}" ]; then # a copy: a later build must not swap the binary under a queued render
  BIN=/root/view-valley-bin/$(basename "$OUT"); mkdir -p "${BIN%/*}"; cp "$CARGO_TARGET_DIR/release/stw" "$BIN"
fi
export STW_TERRAIN_PAGES=${STW_TERRAIN_PAGES:-$STW_DATA/derived/terrain/v4}
one() { # name, flags...
  local n=$1; shift; mkdir -p "$OUT/raw/$n"
  for try in 1 2; do
    tools/gpu-lock --shared timeout 240 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" \
      --materials analytic --trees --forest --rock --shrubs --grass "$@" > "$OUT/raw/$n/log.txt" 2>&1
    if [ -f "$OUT/raw/$n/shot-00000.ppm" ] && ! grep -q "wgpu error" "$OUT/raw/$n/log.txt"; then
      python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=93)" && rm -f "$OUT/raw/$n/"*.ppm && echo "ok $n"; return
    fi
    sleep 8
  done
  echo "FAIL $n: $(tail -3 "$OUT/raw/$n/log.txt" | tr '\n' ' ' | cut -c1-500)"
}
pose() { python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$1'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))"; }
for v in $VIEWS; do
  case $v in
    # vv001's line of sight from 170 m closer (2015 solve is good to about 50 m): short sagebrush
    # steppe instead of the 1.6 m wildrye of the greasewood flat, so the mountain is in view.
    steppe) one steppe $(pose vv001 | sed 's/--stand [^ ]*/--stand 40.605266,-111.933075,69.551,-0.1/') "$@" & ;;
    vv*) one "$v" $(pose "$v") "$@" & ;;
    wide) one wide --stand 40.605266,-111.933075,69.551,1 --fov 40 --utc 2015-07-05T23:21:50 --aod "$(pose vv001 | sed 's/.*--aod //')" "$@" & ;;
    owner) one owner --stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00 --clouds "$@" & ;;
  esac
  while [ "$(jobs -rp | wc -l)" -ge 3 ]; do wait -n; done
done
wait
