#!/bin/bash
# Weathering review poses (materials, ADR 0146): a cliff at 200, 20 and 2 m, blocks, a creek bank.
# Pod: STW_REMOTE_WT=/root/wt tools/remote layers/materials/tools/crust_views.sh OUT "group group" [stw flags]
# A group shares one scene load, so its poses lie within 700 m (the conifer map lags after a longer jump). NOBUILD=1 skips the build. "at:NAME:LAT,LON,HEAD,PITCH:EYE:FOV" adds a free pose.
set -uo pipefail
OUT=$(realpath -m "$1"); GROUPS_=$2; shift 2; mkdir -p "$OUT"
if [ -z "${NOBUILD:-}" ]; then
  [ -e "$CARGO_TARGET_DIR/release/stw" ] && find layers apps -name '*.slang' -newer "$CARGO_TARGET_DIR/release/stw" -exec touch {} +
  CARGO_BUILD_JOBS=4 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A12 | head -80
  [ "${PIPESTATUS[0]}" = 0 ] || { echo "BUILD FAILED, nothing rendered"; exit 1; }
fi
# one shared hold for the whole set, taken after the build
[ -n "${STW_GPU_LOCK_HELD:-}" ] || NOBUILD=1 exec tools/gpu-lock --shared "$0" "$OUT" "$GROUPS_" "$@"
export RAYON_NUM_THREADS=${RAYON_NUM_THREADS:-6}
BIN=${STW_BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--trees --grass --shrubs --rock --forest --materials analytic"
batch() { # name, poses, flags...
  local d=$OUT/raw/$1 list=$2 first=${2%%;*} p e f k v n; shift 2; mkdir -p "$d"
  IFS=: read -r _ p e f <<< "$first"
  for k in 1 2 3 4 5; do
    timeout 280 "$BIN" --headless --no-hud --stand "$p" --eye "$e" --fov "$f" --poses "$list" --shots 0 --shots-dir "$d" \
      --warm "${WARM:-120}" $FULL "$@" > "$d/log.txt" 2>&1 && ! grep -q "wgpu error" "$d/log.txt" && break
    echo "retry $d: $(tail -2 "$d/log.txt" | cut -c1-300)"; sleep 15
  done
  for v in "$d"/*.ppm; do
    [ -e "$v" ] || { echo "FAIL $d"; return; }
    n=$(basename "$v" .ppm); n=${n%-shot-00000}; [ "$n" = shot-00000 ] && n=$(basename "$d")
    python3 -c "import sys; from PIL import Image; Image.open(sys.argv[1]).save(sys.argv[2], quality=93)" "$v" "$OUT/$n.jpg" && rm -f "$v" && echo "ok $n"
  done
}
for g in $GROUPS_; do
  while [ "$(jobs -rp | wc -l)" -ge ${PAR:-3} ]; do wait -n; done
  case $g in
    cliff) batch cliff "c200:40.6575,-111.7765,100,5:120:45;c20:40.6566,-111.7722,95,-10:20:50;c2:40.6563,-111.7722,60,-30:1.7:55;c2up:40.6563,-111.7722,60,8:1.7:55" --utc 2012-06-25T21:30 "$@" & ;;
    # one place a process: the exposure is set at the start
    blocks) batch blocks "stones:40.65909,-111.76706,235,-38:1.2:50;fan:40.65918,-111.76697,235,-14:40:50" --utc 2012-06-25T18:30 "$@" & ;;
    blanche) batch blanche "blanche:40.60069,-111.69003,150,-4:1.7:55" --utc 2012-06-25T18:30 "$@" & ;;
    castle) batch castle "castle:40.5675,-111.6133,172,14:1.7:50" --utc 2012-06-25T18:30 "$@" & ;;
    creek) batch creek "creek-down:40.622750,-111.754933,45,-40:1.7:55;creek:40.622750,-111.754933,45,-12:1.7:55" --utc 2012-06-25T19:30 "$@" & ;;
    bank) batch bank "bank:40.629371,-111.739258,75,3:1.5:55" --utc 2012-06-25T19:30 "$@" & ;;
    air) batch olympus-air "olympus-air:40.6560,-111.7900,95,-8:300:45" --utc 2012-06-26T00:30 "$@" & ;;
    face) batch vv014 "vv014:40.684627,-111.797970,145.63,14.64:5:16.2" --size 1920x1285 --utc 2008-06-12T00:52 --aod 0.07 "$@" & ;;
    at:*) batch "${g//[^a-zA-Z0-9]/_}" "${g#at:}" --utc "${UTC:-2012-06-25T21:30}" "$@" & ;;
  esac
done
wait
