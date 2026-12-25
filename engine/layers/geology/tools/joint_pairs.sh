#!/bin/bash
# Pod: rock without and with the shared joint network, one build, same poses (ADR 0127, joints.rs).
# joint_pairs.sh OUT "arm arm" ["group group"]; BIN. Arms: tip (cells, no wall blocks), net (network on the
# surface), blocks (cells and wall blocks), union (network on the surface and as wall blocks).
set -uo pipefail
OUT=$(realpath -m "$1"); BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}; mkdir -p "$OUT"
run() { # arm group flags...
  local arm=$1 g=$2; shift 2; local d=$OUT/raw/$arm-$g; mkdir -p "$d"
  case $arm in tip) k=2 c=0 ;; net) k=3 c=0 ;; blocks) k=2 c=1 ;; union) k=3 c=1 ;; esac
  STW_CLIFF_LOG=1 STW_QZ_WEATHERED=$k STW_CLIFFS=$c tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$d" --warm "${WARM:-120}" --materials analytic "$@" > "$d/log.txt" 2>&1 \
    || { echo "FAIL $arm $g: $(tail -3 "$d/log.txt" | cut -c1-400)"; return; }
  grep -m1 "wgpu error" "$d/log.txt"
  python3 - "$d" "$OUT/$arm" <<'P'
import glob, os, sys
from PIL import Image
for f in glob.glob(sys.argv[1] + '/*.ppm'):
    n = os.path.basename(f).split('-shot')[0]
    Image.open(f).save(sys.argv[2] + '-' + ('vv014' if n.startswith('shot') else n) + '.jpg', quality=92)
P
  echo "ok $arm $g $(date +%T)"
}
for arm in $2; do
  case " ${3:-near face} " in *" near "*) run $arm near --stand 40.6566,-111.7722,95,-10 --eye 20 --fov 50 --utc 2012-06-26T00:30 --trees --grass --shrubs --rock --forest \
    --poses "near:40.6566,-111.7722,95,-10:20:50;mid:40.6575,-111.7765,100,5:120:45;foot:40.657519,-111.769692,112,15:1.7:60" & ;; esac
  case " ${3:-near face} " in *" air "*|*" face "*) run $arm air --stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30 --trees --grass --shrubs --rock --forest --poses "air:40.6560,-111.7900,95,-8:300:45" &
    run $arm face --stand 40.684627,-111.797970,145.63,14.64 --eye 5 --fov 16.2 --size 1920x1285 --utc 2008-06-12T00:52 --aod 0.07 --trees --forest --rock --shrubs & ;; esac
  wait
done
