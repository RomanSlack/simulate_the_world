#!/bin/bash
# Look loop for the steppe shrubs (pod, via tools/remote): build, then render the named views.
# Usage: layers/shrubs/tools/steppe_look.sh OUT "s1 s5 ..." [extra stw flags]. WARM=120 by default, NOBUILD=1 skips the build.
set -uo pipefail
OUT=$(realpath -m "$1"); VIEWS=$2; shift 2; mkdir -p "$OUT"
if [ -z "${NOBUILD:-}" ]; then
  touch layers/shrubs/shaders/*.slang layers/shrubs/build.rs
  CARGO_BUILD_JOBS=${JOBS:-4} cargo build --release -p stw-app > /tmp/sage_build.log 2>&1 || { grep -E "^ *(error|thread)" -A14 /tmp/sage_build.log | head -120; exit 1; }
fi
BIN=$CARGO_TARGET_DIR/release/stw
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
one() { local n=$1; shift; mkdir -p "$OUT/raw/$n"; local t
  for t in 1 2 3; do
    timeout -k 5 580 tools/gpu-lock --shared timeout -k 5 150 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" $FULL "$@" > "$OUT/raw/$n/log.txt" 2>&1 \
      && ! grep -qE "wgpu error|Out of Memory" "$OUT/raw/$n/log.txt" && break
    rm -f "$OUT/raw/$n/"*.ppm
    [ $t = 3 ] && { echo "FAIL $n"; grep -vE "^ *$" "$OUT/raw/$n/log.txt" | tail -12 | cut -c1-400; return; }
    sleep $((5 * t))
  done
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=94)" && rm -f "$OUT/raw/$n/"*.ppm && echo "ok $n $(grep -m1 'shrubs.steppe: .*placed' "$OUT/raw/$n/log.txt")"; }
P=40.701214,-111.858794     # valley floor, owner pose
B=${BENCH:-40.6700,-111.7900}  # foothill bench below Olympus
J=${UTC:-2012-06-25T21:00}
for v in $VIEWS; do
  while [ "$(jobs -rp | wc -l)" -ge 3 ]; do wait -n; done
  case $v in
    s1) one $v --stand $P,156,-22 --eye 1.6 --fov 45 --utc $J "$@" & ;;       # plants at 2 to 10 m
    s0) one $v --stand $P,156,-30 --eye 1.1 --fov 18 --utc $J "$@" & ;;       # half a metre to two
    s2) one $v --stand $P,156,-5 --eye 1.7 --fov 45 --utc $J "$@" & ;;        # the plain, 5 to 300 m
    s3) one $v --stand $P,120,-1 --eye 2.5 --fov 12 --utc $J "$@" & ;;        # 50 to 500 m
    s4) one $v --stand $P,156,-25 --eye 30 --fov 45 --utc $J "$@" & ;;        # from the air
    s5) one $v --stand $P,300,-6 --eye 1.6 --fov 40 --utc 2012-06-26T01:45 "$@" & ;; # low sun
    b1) one $v --stand $B,110,-8 --eye 1.7 --fov 45 --utc $J "$@" & ;;        # foothill bench
    b2) one $v --stand $B,110,-20 --eye 25 --fov 45 --utc $J "$@" & ;;
    f1) one $v --stand $P,156,-12 --eye 1.6 --fov 45 --utc 2012-09-20T20:00 "$@" & ;; # bloom
    owner) one $v --stand $P,156,2 --utc 2012-06-25T21:00 "$@" & ;;
    ground) one $v --stand $P,156,-35 --utc 2012-06-25T21:00 "$@" & ;;
  esac
done
wait
