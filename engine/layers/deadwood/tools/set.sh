#!/bin/bash
# Dead wood review views (ADR 0142): every pose in one engine start.
#   layers/deadwood/tools/set.sh OUT "name:lat,lon,heading,pitch,eye,fov ..." [stw flags]
# Run from engine/ on the desktop; builds and renders on the pod. BUILD=0 skips the build.
# UTC, WARM and VARIANTS ("on", "off" = STW_DEADWOOD=0) from the environment.
set -uo pipefail
OUT=$1 POSES=$2; shift 2
mkdir -p "$OUT"
names=$(python3 layers/deadwood/tools/tour.py "$OUT/tour.path.toml" $POSES) || exit 1
export STW_REMOTE_WT=${STW_REMOTE_WT:-/root/wt}
tools/remote bash -c "
export CARGO_TARGET_DIR=/root/target/deadwood
if [ ${BUILD:-1} = 1 ]; then
  touch layers/deadwood/shaders/*.slang
  CARGO_BUILD_JOBS=8 cargo build --release -p stw-app 2>&1 | grep -E '^(error|warning: unused|warning: stw)' -A14 && exit 1
fi
frames=\$(echo '$names' | tr ' ' '\n' | sed 's/.*=//' | paste -sd,)
for d in ${VARIANTS:-on off}; do
  (
  raw=$OUT/raw-\$d; mkdir -p \$raw; export STW_FOREST_FLOOR=${FLOOR:-0} STW_FLOOR_DENSITY=${FLOOR:-0}; [ \$d = off ] && export STW_DEADWOOD=0
  tools/gpu-lock --shared timeout 600 /root/target/deadwood/release/stw --headless --no-hud --path $OUT/tour.path.toml --shots \$frames --shots-dir \$raw --warm ${WARM:-90} \
    --clouds --trees --grass --shrubs --rock --forest --materials analytic --utc ${UTC:-2012-06-25T19:00} --per-pass --stats \$raw/stats.json $* > \$raw/log.txt 2>&1 || { echo FAIL \$d; tail -4 \$raw/log.txt | cut -c1-400; }
  for n in $names; do python3 -c \"from PIL import Image; import sys,os; f='\$raw/shot-%05d.ppm'%int(sys.argv[1].split('=')[1]); Image.open(f).save('$OUT/'+sys.argv[1].split('=')[0]+'-\$d.jpg',quality=92); os.remove(f)\" \$n && echo ok \$n \$d; done ) &
done; wait
grep -h 'deadwood' $OUT/raw-on/log.txt | head -4"
