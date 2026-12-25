#!/bin/bash
# Rock review poses from a kilometre out down to a stand on the summit (geology lane).
# Pod: STW_REMOTE_WT=/root/wt tools/remote layers/geology/tools/rock_views.sh OUT "view view" [stw flags]
# Views: face (vv014), air, mid (300 m off the face), near (60 m), stand, down.
set -uo pipefail
OUT=$(realpath -m "$1"); VIEWS=$2; shift 2; mkdir -p "$OUT"
if [ -z "${NOBUILD:-}" ]; then # NOBUILD=1: the caller has just built
find layers apps -name '*.slang' -newer "$CARGO_TARGET_DIR/release/stw" -exec touch {} +
CARGO_BUILD_JOBS=6 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning: unused)|error\[" -A12 | head -60
[ "${PIPESTATUS[0]}" = 0 ] || { echo "BUILD FAILED, nothing rendered"; exit 1; }
fi
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--trees --grass --shrubs --rock --forest --materials analytic"
one() {
  local n=$1; shift; mkdir -p "$OUT/raw/$n"
  tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" "$@" > "$OUT/raw/$n/log.txt" 2>&1 \
    || { echo "FAIL $n: $(tail -3 "$OUT/raw/$n/log.txt" | cut -c1-400)"; return; }
  # out of GPU memory still exits 0 with a black frame
  if grep -q "wgpu error" "$OUT/raw/$n/log.txt"; then echo "FAIL $n: $(grep -m1 "wgpu error" "$OUT/raw/$n/log.txt")"; return; fi
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && rm -f "$OUT/raw/$n/"*.ppm && echo "ok $n"
}
for v in $VIEWS; do
  while [ "$(jobs -rp | wc -l)" -ge 3 ]; do wait -n; done
  case $v in
    face) one face --stand 40.684627,-111.797970,145.63,14.64 --eye 5 --fov 16.2 --size 1920x1285 --utc 2008-06-12T00:52 --aod 0.07 --trees --forest --rock --shrubs --materials analytic "$@" & ;;
    air) one air --stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30 $FULL "$@" & ;;
    mid) one mid --stand 40.6575,-111.7765,100,5 --eye 120 --fov 45 --utc 2012-06-26T00:30 $FULL "$@" & ;;
    near) one near --stand 40.6566,-111.7722,95,-10 --eye 20 --fov 50 --utc 2012-06-26T00:30 $FULL "$@" & ;;
    stand) one stand --stand 40.6563,-111.7722,60,8 --eye 1.7 --fov 55 --utc 2012-06-25T21:30 $FULL "$@" & ;;
    down) one down --stand 40.6563,-111.7722,60,-30 --eye 1.7 --fov 55 --utc 2012-06-25T21:30 $FULL "$@" & ;;
    granite) one granite --stand 40.5700,-111.7560,110,-5 --eye 200 --fov 45 --utc 2012-06-26T00:30 $FULL "$@" & ;;
    # one low-sun face through several lenses: the same rock either side of the level fades
    low*) one $v --stand 40.684627,-111.797970,147.5,14.5 --eye 5 --fov ${v#low} --utc 2008-06-12T01:50 --trees --forest --rock --shrubs --materials analytic "$@" & ;;
    owner) one owner --stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00 --clouds $FULL "$@" & ;;
  esac
done
wait
