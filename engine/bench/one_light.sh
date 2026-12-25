#!/bin/bash
# Lane one-light: does every surface at one point get the same sun and sky? All poses at one
# time of day. Runs on the pod:
#   STW_REMOTE_WT=/root/wt tools/remote bench/one_light.sh "OUT=BINARY ..." "POSES" [stw flags]
# BINARY: a name in /root/one-light-bin. UTC, WARM, SIZE: overrides. No timing claims.
set -uo pipefail
OUTS=$1 POSES=$2; shift 2
list=
for p in $POSES; do case $p in
  creek)   p=creek:40.629371,-111.739258,75,3:1.5:50 ;;       # Big Cottonwood channel, looking up
  bank)    p=bank:40.629290,-111.739350,50,-4:1.7:50 ;;
  slope)   p=slope:40.630270,-111.739258,175,-14:2.5:50 ;;
  foot)    p=foot:40.622856,-111.755110,102,-4:1.7:55 ;;      # narrows at the canyon's mouth
  gully)   p=gully:40.6470,-111.7840,80,8:2:55 ;;             # Tolcats gully, west side of Olympus
  gullyair) p=gullyair:40.6490,-111.7920,95,-8:120:40 ;;
  air)     p=air:40.6560,-111.7900,95,-8:300:45 ;;
  shore)   p=shore:40.60610,-111.69310,151,-1:1.7:56 ;;       # Lake Blanche
  lakeair) p=lakeair:40.60800,-111.69480,148,-12:90:45 ;;
  salt)    p=salt:40.7340,-112.2130,299,-3:12:45 ;;           # Great Salt Lake, towards the setting sun
  jordan)  p=jordan:40.745276,-111.920882,98,-6:1.7:55 ;;     # Jordan River, flat open country
  vv014)   p=$(python3 -c "
import json;p=json.load(open('bench/mountains/views.json'))['vv014']['pose']
print('vv014:%.6f,%.6f,%.3f,%.3f:%.2f:%.4f'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg']))") ;;
esac; list="$list$p;"; done
# One process per pose: after a jump of over 700 m the far conifers keep the earlier place's map.
one() {
  local out=$1 bin=$2 pose=$3 n=${3%%:*}; shift 3
  tools/gpu-lock --shared timeout "${LIMIT:-400}" /root/one-light-bin/$bin --headless --no-hud --stand 40.6294,-111.7393,75,3 --poses "$pose;" \
    --shots 0 --shots-dir "$out/raw" --warm "${WARM:-120}" --size "${SIZE:-1600x900}" --utc "${UTC:-2012-06-25T15:00}" \
    --clouds --trees --grass --shrubs --rock --forest --rivers --materials analytic "$@" > "$out/$n.txt" 2>&1 || { echo "FAIL $out $n"; tail -4 "$out/$n.txt" | cut -c1-300; }
  grep -m3 "wgpu error" "$out/$n.txt"
  local f="$out/raw/$n-shot-00000.ppm"
  [ -f "$f" ] && python3 -c "from PIL import Image; import sys; Image.open(sys.argv[1]).save(sys.argv[2], quality=95)" "$f" "$out/$n.jpg" && echo "ok $out $n"
}
for o in $OUTS; do [ -e "${o%%=*}" ] && { echo "${o%%=*} exists, use a new name"; exit 1; }; mkdir -p "${o%%=*}/raw"; done
IFS=';' read -ra all <<< "$list"
for q in "${all[@]}"; do for o in $OUTS; do
  while [ "$(jobs -rp | wc -l)" -ge 3 ]; do wait -n; done
  one "${o%%=*}" "${o#*=}" "$q" "$@" &
done; done; wait
