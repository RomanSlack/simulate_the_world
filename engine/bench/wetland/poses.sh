#!/bin/bash
# Wetland review poses (swarm lane `wetland`), same flags as bench/swarm_set.sh plus --rivers.
# All poses run one after the other in one shared lock hold: name at most 4 (about 15 s each).
# Runs on the pod: tools/remote env ... bench/wetland/poses.sh OUT_DIR "pose pose ..." [stw flags]
set -uo pipefail
if [ -z "${WETLAND_LOCKED:-}" ]; then WETLAND_LOCKED=1 exec tools/gpu-lock --shared "$0" "$@"; fi
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
WANT=${1:-all}; [ $# -gt 0 ] && shift
BIN=$CARGO_TARGET_DIR/release/stw
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic --rivers"
one() { # name, flags...
  local n=$1; shift
  [ "$WANT" = all ] || [[ " $WANT " == *" $n "* ]] || return 0
  mkdir -p "$OUT/raw/$n"
  timeout 100 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" $FULL "$@" > "$OUT/raw/$n/log.txt" 2>&1 \
    || { echo "FAIL $n: $(tail -4 "$OUT/raw/$n/log.txt" | tr '\n' ' ' | cut -c1-600)"; return; }
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=90)" && rm -f "$OUT/raw/$n/"*.ppm && echo "ok $n"
}
NOON=2012-06-25T21:00; LOW=2012-06-26T01:45
one scan-a --stand 40.7761,-111.9318,0,-35 --eye 500 --fov 50 --utc $NOON "$@"
one scan-b --stand 40.8121,-111.9418,0,-35 --eye 500 --fov 50 --utc $NOON "$@"
one scan-c --stand 40.8658,-111.9652,0,-35 --eye 500 --fov 50 --utc $NOON "$@"
one scan-d --stand 40.6860,-111.9208,0,-35 --eye 500 --fov 50 --utc $NOON "$@"
one scan-e --stand 40.5599,-111.9080,0,-35 --eye 500 --fov 50 --utc $NOON "$@"
one scan-bank --stand 40.8121,-111.94165,0,-4 --utc $NOON "$@"
one scan-f --stand 40.8980,-111.9850,300,-20 --eye 500 --fov 50 --utc $NOON "$@"
one scan-g --stand 40.7800,-112.1500,330,-20 --eye 500 --fov 50 --utc $NOON "$@"
# The three review views of the lane, then the lake shore.
one over --stand 40.6860,-111.9208,0,-35 --eye 500 --fov 50 --utc $NOON "$@"
one bank --stand 40.745276,-111.920882,98,-6 --utc $NOON "$@"
one marsh --stand 40.815067,-111.939611,208,-7 --utc $LOW "$@"
one bank2 --stand 40.639244,-111.922542,271,-6 --utc $NOON "$@"
one marsh2 --stand 40.774631,-111.931172,222,-7 --utc $LOW "$@"
one shore --stand 40.8202,-112.0513,300,-12 --eye 60 --utc $NOON "$@"
one shore500 --stand 40.8202,-112.0400,300,-25 --eye 500 --fov 50 --utc $NOON "$@"
# Owner's stand: no wet ground near, so this is where the layer must cost next to nothing.
one stand --stand 40.701214,-111.858794,156,0 --utc $NOON "$@"
one vv014 --stand 40.684627,-111.797970,145.630,14.640 --eye 5 --fov 16.2 --size 1920x1285 --utc 2008-06-12T00:52 "$@"
