#!/bin/bash
# Live-engine stills for camera-optics-0010 ("dull"), on the pod:
#   tools/remote layers/camera-optics/tools/dull_shots.sh OUT [extra stw args...]
# Every photo-matched view twice: auto exposure (what the owner sees) and the photo's EXIF
# exposure (for radiance comparison). Output OUT/<view>_{auto,exif}.png + .stats.jsonl.
set -euo pipefail
OUT=${1:?out dir}; shift
cargo build --release -p stw-app 2>&1 | grep -E '^error|Finished' | head -5
BIN=$CARGO_TARGET_DIR/release/stw
export STW_TERRAIN_PAGES=${STW_TERRAIN_PAGES:-/data/stw/derived/terrain/v4}
mkdir -p "$OUT"
run() { # name, then stw args
  local name=$1; shift
  local d="$OUT/$name.d"; mkdir -p "$d"
  nice -n 5 tools/gpu-lock --shared timeout 300 "$BIN" --headless --no-hud --shots 0 --shots-dir "$d" \
    --stats "$OUT/$name.stats.jsonl" "$@" > "$OUT/$name.log" 2>&1 || { echo "$name failed"; tail -5 "$OUT/$name.log"; return 0; }
  python3 -c "import sys; from PIL import Image; Image.open(sys.argv[1]).save(sys.argv[2])" "$d/shot-00000.ppm" "$OUT/$name.png"
  rm -rf "$d"
}
view() { # name, exif, stw args
  local name=$1 exif=$2; shift 2
  run "${name}_auto" "$@" "${EXTRA[@]}"
  [ -n "$exif" ] && run "${name}_exif" "$@" --exif "$exif" "${EXTRA[@]}"
  return 0
}
EXTRA=("$@")
for v in ${VIEWS:-vv014 vv003 vv010 vv002 owner vv007}; do
  case $v in
    # vv014: solved pose (manifest solved_*, terrain-0018 resection); roll 1.3 deg not applied.
    vv014) view vv014 5.6,0.008,100 --stand 40.684627,-111.79797,145.627,14.637 --eye 5 --fov 16.342 --size 1920x1285 --utc 2008-06-12T00:52 --warm 64 ;;
    vv003) view vv003 9,0.003125,80 --stand 40.5235,-111.98,84,3 --fov 31 --utc 2016-06-20T19:38 --size 1440x1080 --warm 64 ;;
    vv010) view vv010 8.3,0.0025,80 --stand 40.532,-111.891,110,8 --fov 39.7 --utc 2016-06-20T16:48 --size 1440x1080 --warm 64 ;;
    vv002) view vv002 5.6,0.0025,80 --stand 40.606,-111.944,88,0 --fov 39.3 --utc 2015-07-05T23:35 --size 1440x1080 --warm 64 ;;
    # vv007: from a FrontRunner train near Draper looking SE at Lone Peak; pose guessed (manifest), 4.5 mm on 4.55 mm (53.6 deg).
    vv007) view vv007 3,0.002,80 --stand 40.53,-111.90,110,3 --fov 53.6 --utc 2016-07-06T18:22 --size 1440x1080 --warm 64 ;;
    owner) view owner "" --clouds --trees --materials analytic --stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00 --warm 64 ;;
  esac
done
ls "$OUT"
