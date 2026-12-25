#!/bin/bash
# Dead wood review views (ADR 0142): every pose in one engine start.
#   layers/deadwood/tools/set.sh NAME "name:lat,lon,heading,pitch,eye,fov ..." [stw flags]
# Run from engine/ on the desktop; builds and renders on the pod, images land in out/NAME.
# BUILD=0 skips the build and takes the last binary. UTC, WARM and VARIANTS ("on", "off" =
# STW_DEADWOOD=0) and ENV (one VAR=value for the engine, e.g. STW_ASPEN=1) from the environment. Pod files stay outside the synced tree, so a sync or a
# build during a render does not disturb it.
set -uo pipefail
N=$1 POSES=$2; shift 2
OUT=out/$N; mkdir -p "$OUT"
names=$(python3 layers/deadwood/tools/tour.py "$OUT/tour.path.toml" $POSES) || exit 1
export STW_REMOTE_WT=${STW_REMOTE_WT:-/root/wt}
if [ "${BUILD:-1}" = 1 ]; then
  tools/remote bash -c "export CARGO_TARGET_DIR=/root/target/deadwood; touch layers/deadwood/shaders/*.slang
  CARGO_BUILD_JOBS=8 cargo build --release -p stw-app 2>&1 | grep -E '^(error|warning: unused|warning: stw)' -A14 && exit 1
  mkdir -p /root/dw/bin /root/dw/out; cp /root/target/deadwood/release/stw /root/dw/bin/$N; ln -sfn $N /root/dw/bin/last" || true
fi
pod=$(cat /data/stw/runpod/pod-of/deadwood); ssh="ssh -F /data/stw/runpod/ssh_config"
frames=$(tr ' ' '\n' <<< "$names" | sed 's/.*=//' | paste -sd,)
$ssh $pod "mkdir -p /root/dw/out/$N"; rsync -az -e "$ssh" "$OUT/tour.path.toml" "$pod:/root/dw/out/$N/"
$ssh $pod ". /workspace/env.sh; cd /root/wt/deadwood; O=/root/dw/out/$N; B=\$(readlink -f /root/dw/bin/last)
for d in ${VARIANTS:-on off}; do
  (
  export ${ENV:-STW_NONE=1}; raw=\$O/raw-\$d; mkdir -p \$raw; [ \$d = off ] && export STW_DEADWOOD=0
  tools/gpu-lock --shared timeout 600 \$B --headless --no-hud --path \$O/tour.path.toml --shots $frames --shots-dir \$raw --warm ${WARM:-120} \
    --clouds --clouds-profile valley-view --trees --grass --shrubs --rock --forest --materials analytic --taa on --near-shadows --sky-vis --aod 0.050 --response dorf --no-vignetting --wb scene --utc ${UTC:-2012-06-25T19:00} --per-pass --stats \$raw/stats.json $* > \$raw/log.txt 2>&1 || { echo FAIL \$d; tail -4 \$raw/log.txt | cut -c1-400; }
  for n in $names; do python3 -c \"from PIL import Image; import sys,os; f='\$raw/shot-%05d.ppm'%int(sys.argv[1].split('=')[1]); Image.open(f).save('\$O/'+sys.argv[1].split('=')[0]+'-\$d.jpg',quality=93); os.remove(f)\" \$n && echo ok \$n \$d; done ) &
done; wait
grep -h '^deadwood' \$O/raw-on/log.txt | head -4"
rsync -az -e "$ssh" "$pod:/root/dw/out/$N/" "$OUT/"
