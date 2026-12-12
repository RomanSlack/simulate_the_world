#!/bin/bash
# Live-engine stills for camera-optics-0003, on the pod:
#   tools/remote layers/camera-optics/tools/vv_shots.sh OUT VIEWS [extra stw args...]
# VIEWS: comma-separated subset of: owner (the owner camera, Valley View profile, clouds,
# trees, materials) and photo-matched views of reference photos (vv003, ...; place, time,
# heading, fov and EXIF exposure of the photo, see layers/camera-optics/README.md log).
# Output: OUT/<view>.png plus OUT/<view>.log and OUT/<view>.stats.jsonl.
set -euo pipefail
OUT=${1:?out dir}
VIEWS=${2:?views}
shift 2
EXTRA=("$@")
cargo build --release -p stw-app 2>&1 | grep -E '^error|Finished' | head -5
BIN=$CARGO_TARGET_DIR/release/stw
mkdir -p "$OUT"
# stw rejects a repeated flag, so each default yields to a caller-given flag (as tools/valley-view-live).
given=" $* "
run() { # name, then the view's default stw args (each yields to a caller-given flag; "$@" of the script follows)
  local name=$1; shift
  local D=() f
  while [ $# -gt 0 ]; do
    f=$1; shift
    local v=(); while [ $# -gt 0 ] && [[ $1 != --* ]]; do v+=("$1"); shift; done
    case "$given" in *" $f "*) ;; *) D+=("$f" "${v[@]}") ;; esac
  done
  set -- "${D[@]}" "${EXTRA[@]}"
  local d="$OUT/$name.d"
  mkdir -p "$d"
  nice -n 5 tools/gpu-lock --shared timeout 300 "$BIN" --headless --no-hud --shots 0 --shots-dir "$d" \
    --stats "$OUT/$name.stats.jsonl" "$@" > "$OUT/$name.log" 2>&1 || { echo "$name failed"; tail -5 "$OUT/$name.log"; return 0; }
  python3 -c "import sys; from PIL import Image; Image.open(sys.argv[1]).save(sys.argv[2])" "$d/shot-00000.ppm" "$OUT/$name.png"
  rm -rf "$d"
}
for v in ${VIEWS//,/ }; do
  case $v in
    owner) run owner --clouds --trees --materials analytic --stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00 --warm 64 ;;
    # Photo-matched views (no clouds: the engine's clouds are the 2012 ERA5 day, not the photo's).
    vv003) run vv003 --stand 40.5235,-111.98,84,3 --fov 31 --utc 2016-06-20T19:38 --exif 9,0.003125,80 --size 1440x1080 --warm 64 ;;
    # vv010: Draper, State Street at Lone Peak Hospital; heading from Lone Peak (left) and
    # Timpanogos (right) in frame, fov from 6.3 mm on a 4.55 mm high sensor (39.7 deg).
    vv010) run vv010 --stand "${VV010:-40.532,-111.891,110,8}" --fov 39.7 --utc 2016-06-20T16:48 --exif 8.3,0.0025,80 --size 1440x1080 --warm 64 ;;
    # vv002: West Jordan City Cemetery towards Twin Peaks; 6 mm on a 4.29 mm high sensor (39.3 deg).
    vv002) run vv002 --stand "${VV002:-40.606,-111.944,88,0}" --fov 39.3 --utc 2015-07-05T23:35 --exif 5.6,0.0025,80 --size 1440x1080 --warm 64 ;;
    *) echo "unknown view $v" ;;
  esac
done
ls -la "$OUT"
