#!/bin/bash
# camera-optics-0014 cinematic look A/B on the pod (live engine, apps/stw headless):
#   tools/remote layers/camera-optics/tools/co14_shots.sh OUT BIN [NAME ...]
# NAME is VIEW_LOOK[_wbA] (default: all below); _wbA adds --look-wb A (camera-optics-0014-2).
# Each run is its own short gpu-lock hold.
# Writes OUT/NAME.png and OUT/NAME.ppm.md5 (the raw frame's hash, for byte-identity checks).
set -euo pipefail
OUT=${1:?out dir}; BIN=${2:?stw binary}; shift 2
mkdir -p "$OUT"
OWNER=(--clouds --trees --grass --materials analytic --stand 40.701214,-111.858794,156,2 --warm 64)
VV014=(--forest --clouds --trees --grass --materials analytic --stand 40.656,-111.835,92,11 --eye 10 --fov 16.3 --utc 2008-06-12T00:52 --warm 64)
run() { # name, then stw args
  local name=$1; shift
  local d="$OUT/$name.d"; mkdir -p "$d"
  nice -n 5 tools/gpu-lock --shared timeout 280 "$BIN" --headless --no-hud --shots 0 --shots-dir "$d" "$@" \
    > "$OUT/$name.log" 2>&1 || { echo "$name failed"; tail -5 "$OUT/$name.log"; return 0; }
  md5sum < "$d/shot-00000.ppm" | cut -d' ' -f1 > "$OUT/$name.ppm.md5"
  python3 -c "import sys; from PIL import Image; Image.open(sys.argv[1]).save(sys.argv[2])" "$d/shot-00000.ppm" "$OUT/$name.png"
  rm -rf "$d"
  echo "$name $(cat "$OUT/$name.ppm.md5")"
}
for v in ${@:-owner1500_off owner1500_agx owner1500_cine owner2030_off owner2030_agx owner2030_cine vv014_off vv014_cine}; do
  case $v in
    owner1500_*) t=2012-06-25T21:00 ;;
    owner2030_*) t=2012-06-26T02:30 ;;
  esac
  IFS=_ read -r _ look wb <<< "$v"; [ "$look" = cine ] && look=cinematic
  [ "$look" = off ] && la=() || la=(--look "$look")
  [ -n "$wb" ] && la+=(--look-wb "${wb#wb}")
  case $v in
    owner*) run "$v" "${OWNER[@]}" --utc "$t" "${la[@]}" ;;
    vv014*) run "$v" "${VV014[@]}" "${la[@]}" ;;
  esac
done
