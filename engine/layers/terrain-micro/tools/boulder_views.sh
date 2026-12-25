#!/bin/bash
# Loose-rock review poses, 2 km down to 1 m (terrain-micro, ADR 0112).
# Pod: STW_REMOTE_WT=/root/wt tools/remote layers/terrain-micro/tools/boulder_views.sh OUT "view view" [stw flags]
# NOBUILD=1 skips the build. Views are defined below; "at:NAME:LAT,LON,HEAD,PITCH:EYE:FOV" adds a free pose.
set -uo pipefail
export CARGO_TARGET_DIR=${BOULDERS_TARGET:-/root/target/boulders-x} # /dev/shm on the pod is noexec
OUT=$(realpath -m "$1"); VIEWS=$2; shift 2; mkdir -p "$OUT"
if [ -z "${NOBUILD:-}" ]; then
  [ -e "$CARGO_TARGET_DIR/release/stw" ] && find layers apps -name '*.slang' -newer "$CARGO_TARGET_DIR/release/stw" -exec touch {} +
  CARGO_BUILD_JOBS=4 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A12 | head -80
  [ "${PIPESTATUS[0]}" = 0 ] || { echo "build failed"; exit 1; }
fi
export RAYON_NUM_THREADS=${RAYON_NUM_THREADS:-6}
BIN=$CARGO_TARGET_DIR/release/stw
FULL="--trees --grass --shrubs --rock --forest --materials analytic"
one() { # retries: the shared card runs out of memory when many lanes render at once
  local n=$1 k; shift; mkdir -p "$OUT/raw/$n"
  for k in 1 2 3 4; do
    tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" "$@" > "$OUT/raw/$n/log.txt" 2>&1 \
      && ! grep -q "wgpu error" "$OUT/raw/$n/log.txt" && break
    [ "$k" = 4 ] && { echo "FAIL $n: $(tail -3 "$OUT/raw/$n/log.txt" | cut -c1-400)"; return; }
    echo "retry $n"; sleep 8
  done
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && rm -f "$OUT/raw/$n/"*.ppm && echo "ok $n"
}
at() { one "$1" --stand "$2" --eye "$3" --fov "$4" --utc "${UTC:-2012-06-25T22:30}" $FULL "${@:5}"; }
for v in $VIEWS; do
  while [ "$(jobs -rp | wc -l)" -ge 3 ]; do wait -n; done
  case $v in
    at:*) IFS=: read -r _ n p e f <<< "$v"; at "$n" "$p" "$e" "$f" "$@" & ;;
    summit) at summit 40.6563,-111.7722,60,-8 1.7 55 "$@" & ;;
    gully) at gully 40.6575,-111.7765,100,5 120 45 "$@" & ;;
    # on the talus under the Olympus north cliffs, at eye level and at arm's length
    talus) at talus 40.65909,-111.76706,235,-8 1.7 55 "$@" & ;;
    stones) at stones 40.65909,-111.76706,235,-38 1.2 50 "$@" & ;;
    fan) at fan 40.65918,-111.76697,235,-14 40 50 "$@" & ;;
    # Devils Castle above Cecret Lake (carbonate cliff, talus at its foot; photo ab082)
    castle) at castle 40.5675,-111.6133,172,14 1.7 50 "$@" & ;;
    castle-far) at castle-far 40.5745,-111.6150,172,10 30 40 "$@" & ;;
    face) one face --stand 40.684627,-111.797970,145.63,14.64 --eye 5 --fov 16.2 --size 1920x1285 --utc 2008-06-12T00:52 --aod 0.07 $FULL "$@" & ;;
    owner) one owner --stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00 --clouds $FULL "$@" & ;;
  esac
done
wait
