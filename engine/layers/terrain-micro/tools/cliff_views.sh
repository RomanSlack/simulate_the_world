#!/bin/bash
# Rock wall review poses, 1 m to 1 km (terrain-micro cliffs, ADR 0127).
# Pod: STW_REMOTE_WT=/root/wt tools/remote layers/terrain-micro/tools/cliff_views.sh OUT "view view" [stw flags]
# NOBUILD=1 skips the build. "at:NAME:LAT,LON,HEAD,PITCH:EYE:FOV" adds a free pose. UTC, WARM, SIZE override.
set -uo pipefail
export CARGO_TARGET_DIR=${CLIFFS_TARGET:-/root/target/cliffs}
OUT=$(realpath -m "$1"); VIEWS=$2; shift 2; mkdir -p "$OUT"
if [ -z "${NOBUILD:-}" ]; then
  [ -e "$CARGO_TARGET_DIR/release/stw" ] && find layers apps -name '*.slang' -newer "$CARGO_TARGET_DIR/release/stw" -exec touch {} +
  CARGO_BUILD_JOBS=${JOBS:-6} cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A12 | head -80
  [ "${PIPESTATUS[0]}" = 0 ] || { echo "BUILD FAILED, nothing rendered"; exit 1; }
fi
export RAYON_NUM_THREADS=${RAYON_NUM_THREADS:-6}
BIN=$CARGO_TARGET_DIR/release/stw
FULL="--trees --grass --shrubs --rock --forest --materials analytic"
# "near" and "mid" look at the Olympus north face; W* stand at the foot of a wall or on it
declare -A POSE=(
  [near]=40.6566,-111.7722,95,-10:20:50 [mid]=40.6575,-111.7765,100,5:120:45 [far]=40.6560,-111.7900,95,-8:300:45
  [W1]=40.657519,-111.769692,112,15:1.7:60 [W2]=40.661086,-111.772414,90,15:1.7:60 [W3]=40.656022,-111.773198,0,15:1.7:60
  [W4]=40.649843,-111.766001,45,12:1.7:60 [W5]=40.658546,-111.770917,270,15:1.7:60
)
list=; first=
for v in $VIEWS; do
  case $v in at:*) p=${v#at:} ;; *) p=$v:${POSE[$v]} ;; esac
  list+="$p;"; first=${first:-$p}
done
IFS=: read -r _ p e f <<< "$first"
mkdir -p "$OUT/raw"
# one engine start for all of them
tools/gpu-lock --shared timeout 400 "$BIN" --headless --no-hud --stand "$p" --eye "$e" --fov "$f" --poses "$list" --shots 0 --shots-dir "$OUT/raw" \
  --warm "${WARM:-100}" --utc "${UTC:-2012-06-25T23:00}" $FULL "$@" > "$OUT/raw/log.txt" 2>&1 || echo "FAIL $(tail -3 "$OUT/raw/log.txt" | cut -c1-600)"
grep -m1 -A3 "wgpu error" "$OUT/raw/log.txt"
for f in "$OUT"/raw/*-shot-00000.ppm; do
  n=$(basename "$f" -shot-00000.ppm)
  python3 -c "from PIL import Image; Image.open('$f').save('$OUT/$n.jpg', quality=92)" && rm -f "$f" && echo "ok $n"
done
grep "cliffs:" "$OUT/raw/log.txt" | tail -8
