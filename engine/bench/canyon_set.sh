#!/bin/bash
# Canyon floor transfer test (lane canyon): standpoints on Big Cottonwood Creek near
# 40.6294 N 111.7393 W, one engine start per binary. Run on the desktop from engine/, one call
# at a time (tools/remote mirrors the worktree, so overlapping calls delete each other's images).
#   bench/canyon_set.sh "OUT[=BINARY] ..." "POSES" [stw flags]
# BINARY: name in the pod's target/release, default stw. POSES: any of creek (in the channel,
# looking upstream) bank (beside the water) slope (100 m up the oak side, looking down on the
# creek and the fir side) floor (the ground of the bank) or name:lat,lon,heading,pitch,eye,fov.
# UTC, WARM: overrides.
set -uo pipefail
OUTS=$1 POSES=${2:-creek bank slope floor}; shift; [ $# -gt 0 ] && shift
stops=()
for p in $POSES; do case $p in
  creek) p=creek:40.629371,-111.739258,75,3,1.5,50 ;;
  bank) p=bank:40.629290,-111.739350,50,-4,1.7,50 ;;
  slope) p=slope:40.630270,-111.739258,175,-14,2.5,50 ;;
  floor) p=floor:40.629250,-111.739100,110,-28,1.6,50 ;;
esac; stops+=("$p"); done
mkdir -p out
names=$(python3 layers/trees-broadleaf/tools/tour.py out/canyon.path.toml "${stops[@]}") || exit 1
export STW_REMOTE_WT=${STW_REMOTE_WT:-/root/wt}
tools/remote bash -c "
frames=\$(echo '$names' | tr ' ' '\n' | sed 's/.*=//' | paste -sd,)
one() {
  out=\${1%%=*}; bin=\${1#*=}; [ \$bin = \$1 ] && bin=stw
  raw=/tmp/canyon-\$\$-\$(basename \$out); mkdir -p \$raw \$out
  tools/gpu-lock --shared timeout 400 \$CARGO_TARGET_DIR/release/\$bin --headless --no-hud --path out/canyon.path.toml --shots \$frames --shots-dir \$raw --warm ${WARM:-90} \
    --trees --grass --shrubs --rock --forest --rivers --near-shadows --sky-vis --materials analytic --utc ${UTC:-2012-06-25T20:00} --per-pass --stats \$raw/stats.json $* > \$raw/log.txt 2>&1 || { echo FAIL \$out; tail -4 \$raw/log.txt | cut -c1-400; }
  for n in $names; do python3 -c \"from PIL import Image; import sys; Image.open('\$raw/shot-%05d.ppm'%int(sys.argv[1].split('=')[1])).save('\$out/'+sys.argv[1].split('=')[0]+'.jpg',quality=92)\" \$n && echo ok \$out \$n; done
  cp \$raw/log.txt \$raw/stats*.json \$out/; rm -r \$raw
}
for o in $OUTS; do one \$o & done; wait"
