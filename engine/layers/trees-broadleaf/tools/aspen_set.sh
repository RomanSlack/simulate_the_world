#!/bin/bash
# Aspen review views (ADR 0113). Run on the desktop from engine/: builds and renders on the pod,
# every pose of one date in one engine start.
#   layers/trees-broadleaf/tools/aspen_set.sh OUT "POSES" "DATES" [stw flags]
# POSES: any of inside edge far top or name:lat,lon,heading,pitch,eye,fov. DATES: jun sep jan may oct.
# BUILD=0 skips the build; BIN=PATH is the stw to run on the pod (default: this lane's build).
set -uo pipefail
OUT=$1 POSES=${2:-inside edge far}; DATES=${3:-jun}; shift 3
stops=()
for p in $POSES; do case $p in
  inside) p=inside:40.632404,-111.642418,20,4,1.7,50 ;;
  edge) p=edge:40.626465,-111.641441,20,6,1.7,50 ;;
  far) p=far:40.6200,-111.6179,0,-4,250,30 ;;
  top) p=top:40.6260,-111.6424,0,-30,700,50 ;;
esac; stops+=("$p"); done
mkdir -p "$OUT"
names=$(python3 layers/trees-broadleaf/tools/tour.py "$OUT/tour.path.toml" "${stops[@]}") || exit 1
export STW_REMOTE_WT=${STW_REMOTE_WT:-/root/wt}
tools/remote bash -c "
export CARGO_TARGET_DIR=/root/target/aspen-x CARGO_INCREMENTAL=0
if [ ${BUILD:-1} = 1 ]; then
  touch layers/trees-broadleaf/shaders/*.slang layers/trees-conifer/stand/shaders/stand.slang
  CARGO_BUILD_JOBS=4 cargo build --release -p stw-app 2>&1 | grep -E '^(error|warning: unused)' -A14 && exit 1
fi
frames=\$(echo '$names' | tr ' ' '\n' | sed 's/.*=//' | paste -sd,)
for d in $DATES; do
  case \$d in jun) u=2012-06-25T20:00 ;; sep) u=2012-09-27T20:00 ;; jan) u=2012-01-20T20:00 ;; may) u=2012-06-06T20:00 ;; oct) u=2012-10-08T20:00 ;; esac
  (
  raw=$OUT/raw-\$d; mkdir -p \$raw
  STW_ASPEN=1 tools/gpu-lock --shared timeout 400 ${BIN:-/root/target/aspen-x/release/stw} --headless --no-hud --path $OUT/tour.path.toml --shots \$frames --shots-dir \$raw --warm ${WARM:-90} \
    --trees --grass --shrubs --rock --forest --materials analytic --aod 0.05 --response dorf --no-vignetting --wb scene --utc \$u --per-pass --stats \$raw/stats.json $* > \$raw/log.txt 2>&1 || { echo FAIL \$d; tail -4 \$raw/log.txt | cut -c1-400; }
  for n in $names; do python3 -c \"from PIL import Image; import sys,os; f='\$raw/shot-%05d.ppm'%int(sys.argv[1].split('=')[1]); Image.open(f).save('$OUT/'+sys.argv[1].split('=')[0]+'-\$d.jpg',quality=92); os.remove(f)\" \$n && echo ok \$n \$d; done ) &
done; wait
grep -h 'trees-broadleaf' $OUT/raw-*/log.txt | sort | uniq -c | head -8"
