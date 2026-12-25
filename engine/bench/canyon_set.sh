#!/bin/bash
# Canyon floor transfer test (lane canyon): standpoints on Big Cottonwood Creek near
# 40.6294 N 111.7393 W, all rendered by one engine start. Run on the desktop from engine/.
#   bench/canyon_set.sh OUT "POSES" [stw flags]
# POSES: any of creek (in the channel, looking upstream) bank (beside the water) slope (100 m up
# the oak side, looking down on the creek and the fir side) floor (the ground of the bank)
# or name:lat,lon,heading,pitch,eye,fov. BIN: engine binary on the pod. UTC, WARM: overrides.
set -uo pipefail
OUT=$1 POSES=${2:-creek bank slope floor}; shift 2
stops=()
for p in $POSES; do case $p in
  creek) p=creek:40.629371,-111.739258,75,3,1.5,50 ;;
  bank) p=bank:40.629290,-111.739350,50,-4,1.7,50 ;;
  slope) p=slope:40.630270,-111.739258,175,-14,2.5,50 ;;
  floor) p=floor:40.629250,-111.739100,110,-28,1.6,50 ;;
esac; stops+=("$p"); done
mkdir -p "$OUT"
names=$(python3 layers/trees-broadleaf/tools/tour.py "$OUT/tour.path.toml" "${stops[@]}") || exit 1
export STW_REMOTE_WT=${STW_REMOTE_WT:-/root/wt}
tools/remote bash -c "
frames=\$(echo '$names' | tr ' ' '\n' | sed 's/.*=//' | paste -sd,)
raw=$OUT/raw; mkdir -p \$raw
tools/gpu-lock --shared timeout 400 ${BIN:-\$CARGO_TARGET_DIR/release/stw} --headless --no-hud --path $OUT/tour.path.toml --shots \$frames --shots-dir \$raw --warm ${WARM:-90} \
  --trees --grass --shrubs --rock --forest --rivers --near-shadows --sky-vis --materials analytic --utc ${UTC:-2012-06-25T20:00} --per-pass --stats \$raw/stats.json $* > \$raw/log.txt 2>&1 || { echo FAIL; tail -4 \$raw/log.txt | cut -c1-400; }
for n in $names; do python3 -c \"from PIL import Image; import sys,os; f='\$raw/shot-%05d.ppm'%int(sys.argv[1].split('=')[1]); Image.open(f).save('$OUT/'+sys.argv[1].split('=')[0]+'.jpg',quality=92); os.remove(f)\" \$n && echo ok \$n; done
grep -h -E 'streamside|WARN|instances|leaves \(' \$raw/log.txt | tail -8"
