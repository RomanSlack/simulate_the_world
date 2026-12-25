#!/bin/bash
# One build, one process per picture size: every tuning at every view (temporary tuning tool).
# TAG "view view" name=KIND:a,b,c,d ... ; SKIP=1 renders with the kept binary, no build
TAG=$1; V=$2; shift 2; OUT=$PWD/out/$TAG; RAW=/root/tbraw/$TAG; mkdir -p "$OUT" "$RAW" /root/tbbin
if [ -z "${SKIP:-}" ]; then
find layers apps -name '*.slang' -newer "$CARGO_TARGET_DIR/release/stw" -exec touch {} +
CARGO_BUILD_JOBS=4 cargo build --release -p stw-app 2>&1 | grep -E "^error|error\[|error:" -A12 | head -60
[ "${PIPESTATUS[0]}" = 0 ] || { echo "BUILD FAILED"; exit 1; }
cp "$CARGO_TARGET_DIR/release/stw" "/root/tbbin/stw-$TAG"
echo "built $TAG $(date +%T)"
fi
export STW_ROCK_EVERY=${WARM:-120}
run() { # size-group flags... with POSES/XS set
  local g=$1; shift
  STW_ROCK_X=$XS tools/gpu-lock --shared timeout 300 /root/tbbin/stw-$TAG --headless --no-hud --shots 0 --shots-dir "$RAW/$g" --warm "$STW_ROCK_EVERY" --poses "$POSES" --trees --forest --rock --shrubs --materials analytic "$@" > "$RAW/$g.log" 2>&1 || echo "FAIL $g $(tail -3 "$RAW/$g.log" | cut -c1-300)"
  grep -m1 "wgpu error" "$RAW/$g.log"
  python3 - "$OUT" "$RAW/$g" <<'P'
import glob,os,sys
from PIL import Image
for f in glob.glob(sys.argv[2]+'/*.ppm'):
    Image.open(f).save(sys.argv[1]+'/'+os.path.basename(f).split('-shot')[0]+'.jpg',quality=92)
P
  echo "ok $g $(date +%T)"
}
sel() { # view:pose... -> POSES, XS
  POSES=; XS=
  for p in "$@"; do case " $V " in *" ${p%%:*} "*) for a in "${VARS[@]}"; do POSES+="${p%%:*}_${a%%=*}:${p#*:};"; XS+="${a#*=};"; done;; esac; done; XS=${XS%;}; [ -n "$POSES" ]
}
VARS=("$@")
if sel "face:40.684627,-111.797970,145.63,14.64:5:16.2"; then run face --stand 40.684627,-111.797970,145.63,14.64 --size 1920x1285 --utc 2008-06-12T00:52 --aod 0.07 & fi
if sel "air:40.6560,-111.7900,95,-8:300:45" "mid:40.6575,-111.7765,100,5:120:45" "near:40.6566,-111.7722,95,-10:20:50"; then run other --stand 40.6560,-111.7900,95,-8 --grass --utc 2012-06-26T00:30 & fi
wait; echo "done $TAG"
