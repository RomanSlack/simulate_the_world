#!/bin/bash
# camera-optics-0015 renders on the pod (live engine, apps/stw headless), --warm 400 (lighting-gi-0014):
#   tools/remote layers/camera-optics/tools/co15_shots.sh OUT TAG [extra stw flags...]
# Renders the three matched bench/mountains views (bench/mountains/render.sh poses, TAA as the bench: off)
# plus vv009 with TAA on, and the owner view at 15:00 and 20:30 (TAA on, as tools/valley-view-live).
# bench/mountains/render.sh renders a clean camera (scoring) unless --photo-camera is given.
# Writes OUT/TAG_NAME.png. Each render is its own short shared gpu-lock hold.
set -euo pipefail
OUT=${1:?out dir}; TAG=${2:?tag}; shift 2
mkdir -p "$OUT"
cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A8 || true
BIN=$CARGO_TARGET_DIR/release/stw
png() { python3 -c "import sys; from PIL import Image; Image.open(sys.argv[1]).save(sys.argv[2])" "$1" "$2"; }
for v in ${VIEWS:-vv009 vv001 vv014}; do
  d=$OUT/$TAG.$v.d
  bench/mountains/render.sh "$v" "$d" --warm 400 "$@" >/dev/null && png "$d/shot-00000.ppm" "$OUT/${TAG}_$v.png" && echo "${TAG}_$v ok"
  [ "$v" = vv009 ] && { bench/mountains/render.sh vv009 "$d.taa" --warm 400 --taa on "$@" >/dev/null && png "$d.taa/shot-00000.ppm" "$OUT/${TAG}_vv009taa.png" && echo "${TAG}_vv009taa ok"; rm -rf "$d.taa"; }
  rm -rf "$d"
done
O=(); for x in "$@"; do [ "$x" = --photo-camera ] || O+=("$x"); done  # stw has no --photo-camera (render.sh's)
OWNER=(--clouds --trees --grass --materials analytic --stand 40.701214,-111.858794,156,2 --warm 400 --taa on)
for t in ${OWNER_TIMES:-1500 2030}; do
  case $t in 1500) u=2012-06-25T21:00 ;; 2030) u=2012-06-26T02:30 ;; esac
  d=$OUT/$TAG.owner$t.d; mkdir -p "$d"
  tools/gpu-lock --shared timeout 300 "$BIN" --headless --no-hud --shots 0 --shots-dir "$d" "${OWNER[@]}" --utc $u "${O[@]}" > "$OUT/${TAG}_owner$t.log" 2>&1 \
    && png "$d/shot-00000.ppm" "$OUT/${TAG}_owner$t.png" && echo "${TAG}_owner$t ok" || { echo "owner$t failed"; tail -3 "$OUT/${TAG}_owner$t.log"; }
  rm -rf "$d"
done
