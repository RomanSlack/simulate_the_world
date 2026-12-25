#!/bin/bash
# What the air adds to the pictures (ADR 0184). Runs on the pod through tools/remote.
#   bench/haze.sh split OUT VIEW EV100   the view at one fixed exposure: full, surface (no air in
#                                        front), air (its light alone), noaer (gases only), layer
#   bench/haze.sh ab OUT VIEW [flags]    the live picture: old profile, default, STW_HAZE_LAYER=1
#   bench/haze.sh one OUT VIEW NAME VAR=VALUE [flags]
# VIEW: a solved photo pose of bench/mountains/views.json, or a name below. One render at a time.
set -uo pipefail
mode=$1; OUT=$(realpath -m "$2"); V=$3; shift 3
BIN=$CARGO_TARGET_DIR/release/stw
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
P=40.701214,-111.858794
case $V in
  lowsun) A="--stand $P,120,4 --utc 2012-06-26T01:45 $FULL" ;;
  dawn) A="--stand 40.6560,-111.7900,300,-4 --eye 900 --fov 45 --utc 2012-06-25T13:30 $FULL" ;;
  dawnvalley) A="--stand $P,120,4 --utc 2012-06-25T14:00 --trees --grass --shrubs --rock --forest --materials analytic" ;;
  winter) A="--stand 40.6560,-111.7900,300,-4 --eye 900 --fov 45 --utc 2012-01-15T17:00 --trees --grass --shrubs --rock --forest --materials analytic" ;;
  orbit) A="--stand 40.70,-111.86,0,-89 --eye 400000 --fov 45 --utc 2012-06-25T21:00 --materials analytic" ;;
  *) A=$(python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$V'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+('' if '--aod' in '$*' else ' --aod %s'%v['aod550']))") 
     A="$A --materials analytic --trees --forest --rock --shrubs" ;;
esac
one() { # name, VAR=value, flags...
  local n=$V-$1 e=$2; shift 2; mkdir -p "$RAW/$n"
  env $e tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots 0 --shots-dir "$RAW/$n" --warm "${WARM:-120}" $A "$@" > "$RAW/$n/log.txt" 2>&1 \
    || { echo "FAIL $n: $(tail -2 "$RAW/$n/log.txt" | tr '\n' ' ' | cut -c1-300)"; return; }
  python3 -c "from PIL import Image; Image.open('$RAW/$n/shot-00000.ppm').save('$OUT/$n.${EXT:-jpg}', quality=92)"
  echo "ok $n $(grep -o 'ev100 [0-9.-]*' "$RAW/$n/log.txt" | tail -1)"
}
RAW=${HAZE_RAW:-/root/haze-raw}/$(basename "$OUT"); mkdir -p "$OUT" "$RAW"  # PPMs stay on the pod
if [ "$mode" = split ]; then
  F=$(python3 -c "print('%.3f,0.004,100' % (2 ** $1 * 0.004) ** 0.5)"); shift
  EXT=png; X="--exif $F --no-shadow-chroma"
  one full STW_NOOP=1 $X
  one surface STW_AIR_SPLIT=surface $X
  one air STW_AIR_SPLIT=air $X
  one layer STW_HAZE_LAYER=1 $X
  A=$(sed 's/--aod [0-9.]*//' <<< "$A"); one noaer STW_NOOP=1 $X --aod 0.0001
elif [ "$mode" = one ]; then
  n=$1 e=$2; shift 2; one "$n" "$e" "$@"
else
  one old STW_HAZE_STIRRED=0 "$@"      # OPAC profile, before ADR 0301
  one stirred STW_NOOP=1 "$@"         # the default
  one layer STW_HAZE_LAYER=1 "$@"
fi
