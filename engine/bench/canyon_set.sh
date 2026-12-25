#!/bin/bash
# Canyon floor transfer test (lane canyon): standpoints on Big Cottonwood Creek near
# 40.6294 N 111.7393 W, one engine start per binary. Run on the desktop from engine/, results are
# written outside the worktree on the pod (tools/remote mirrors it, so overlapping calls would
# delete each other's images) and copied back at the end.
#   bench/canyon_set.sh "OUT[=BINARY] ..." "POSES" [stw flags]
# BINARY: name in the pod's target/release, default stw; +VAR=VALUE sets one variable for it. POSES: any of creek (in the channel,
# looking upstream) bank (beside the water) slope (100 m up the oak side, looking down on the
# creek and the fir side) floor (on the flat of the north bank, towards the water) edge (at the
# water, downstream: the clearest view) air (60 m above the canyon floor) or name:lat,lon,heading,pitch,eye,fov.
# UTC, WARM: overrides. ENVS: environment for the engine (STW_GRASS_DEBUG=1).
set -uo pipefail
OUTS=$1 POSES=${2:-creek bank slope floor}; shift; [ $# -gt 0 ] && shift
stops=()
for p in $POSES; do case $p in
  creek) p=creek:40.629371,-111.739258,75,3,1.5,50 ;;
  bank) p=bank:40.629290,-111.739350,50,-4,1.7,50 ;;
  slope) p=slope:40.630270,-111.739258,175,-14,2.5,50 ;;
  floor) p=floor:40.629500,-111.739150,215,-20,1.6,50 ;;
  edge) p=edge:40.629420,-111.739050,250,-10,1.8,60 ;;
  air) p=air:40.629000,-111.743000,80,-14,60,50 ;;
esac; stops+=("$p"); done
mkdir -p out; P=canyon-$$.path.toml
names=$(python3 layers/trees-broadleaf/tools/tour.py out/$P "${stops[@]}") || exit 1
export STW_REMOTE_WT=${STW_REMOTE_WT:-/root/wt}
# One lock hold for the whole set: every binary in turn, so the pairs come from one GPU.
tools/remote bash -c "
cp out/$P /tmp/$P; cat > /tmp/$P.sh <<'EOS'
frames=\$(echo '$names' | tr ' ' '\n' | sed 's/.*=//' | paste -sd,)
one() { # OUT[=BINARY[+VAR=VALUE]]
  out=\${1%%=*}; bin=\${1#*=}; [ \$bin = \$1 ] && bin=stw; var=; case \$bin in *+*) var=\${bin#*+}; bin=\${bin%%+*};; esac
  out=/tmp/canyon-out/\$(basename \$out); raw=\$out/raw; rm -rf \$out; mkdir -p \$raw
  timeout 200 env \$var ${ENVS:-} \$CARGO_TARGET_DIR/release/\$bin --headless --no-hud --path /tmp/$P --shots \$frames --shots-dir \$raw --warm ${WARM:-90} \
    --trees --grass --shrubs --rock --forest --rivers --near-shadows --sky-vis --materials analytic --utc ${UTC:-2012-06-25T20:00} --per-pass --stats \$raw/stats.json $* > \$raw/log.txt 2>&1 || { echo FAIL \$out; tail -4 \$raw/log.txt | cut -c1-400; }
}
for o in $OUTS; do one \$o; done
EOS
tools/gpu-lock --shared bash /tmp/$P.sh
for o in $OUTS; do out=/tmp/canyon-out/\$(basename \${o%%=*}); raw=\$out/raw
  for n in $names; do python3 -c \"from PIL import Image; import sys; Image.open('\$raw/shot-%05d.ppm'%int(sys.argv[1].split('=')[1])).save('\$out/'+sys.argv[1].split('=')[0]+'.jpg',quality=92)\" \$n && echo ok \$out \$n; done
  cp \$raw/log.txt \$raw/stats*.json \$out/; rm -r \$raw
done"
H=$(cat "/data/stw/runpod/pod-of/canyon" 2>/dev/null || echo stw-pod3)
for o in $OUTS; do d=${o%%=*}; mkdir -p "$d"; scp -q -F /data/stw/runpod/ssh_config "$H:/tmp/canyon-out/$(basename "$d")/*.*" "$d/"; done
rm "out/$P"
