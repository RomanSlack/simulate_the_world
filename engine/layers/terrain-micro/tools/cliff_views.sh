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
# every view of one run shares the date (UTC) and one engine start
declare -A POSE=(
  [near]=40.6566,-111.7722,95,-10,20,50 [mid]=40.6575,-111.7765,100,5,120,45
  [A]=40.661086,-111.772414,90,15,1.7,60 [B]=40.662978,-111.779824,90,15,1.7,60
  [D]=40.649843,-111.766001,45,12,1.7,60 [E]=40.658546,-111.770917,270,15,1.7,60
)
names=(); stops=()
for v in $VIEWS; do
  case $v in at:*) IFS=: read -r _ n p e f <<< "$v"; names+=("$n"); stops+=("$p,$e,$f") ;; *) names+=("$v"); stops+=("${POSE[$v]}") ;; esac
done
IFS=, read -r la lo he pi ey fo <<< "${stops[0]}"
rest=$(IFS=';'; echo "${stops[*]:1}"); [ -n "$rest" ] && export STW_STOPS=$rest
frames=$(seq -s, 0 100 $((100 * (${#stops[@]} - 1))))
mkdir -p "$OUT/raw"
tools/gpu-lock --shared timeout 400 "$BIN" --headless --no-hud --shots "$frames" --shots-dir "$OUT/raw" --warm "${WARM:-100}" \
  --stand "$la,$lo,$he,$pi" --eye "$ey" --fov "$fo" --utc "${UTC:-2012-06-25T23:00}" $FULL "$@" > "$OUT/raw/log.txt" 2>&1 || { echo "FAIL $(tail -3 "$OUT/raw/log.txt" | cut -c1-600)"; }
grep -m1 -A3 "wgpu error" "$OUT/raw/log.txt"
for k in "${!names[@]}"; do
  f=$OUT/raw/shot-$(printf %05d $((100 * k))).ppm
  [ -e "$f" ] && python3 -c "from PIL import Image; Image.open('$f').save('$OUT/${names[$k]}.jpg', quality=92)" && rm -f "$f" && echo "ok ${names[$k]}"
done
grep "cliffs:" "$OUT/raw/log.txt" | tail -${#names[@]}
