#!/bin/bash
# Bedrock blocks (ADR 0177) with and without, one binary.
# Pod: STW_REMOTE_WT=/root/wt tools/remote layers/terrain-micro/tools/outcrop_views.sh OUT "near mid air vv014" "0 1" [stw flags]
# NOBUILD=1 skips the build. WARM, UTC override. "NAME=LAT,LON,HEAD,PITCH:EYE:FOV" adds a pose.
set -uo pipefail
[ -d "${B3_RUSTUP:-/none}" ] && export RUSTUP_HOME=$B3_RUSTUP
OUT=$(realpath -m "$1"); VIEWS=$2; MODES=$3; shift 3
[ -e "$OUT" ] && { echo "$OUT exists: take a new name, nothing is deleted or written over"; exit 1; }
RAW=${RAW:-/root/b3raw}/$(basename "$OUT"); mkdir -p "$OUT" # raw frames stay on the pod
SLOT=$([ -x /root/l2/l2slot ] && echo /root/l2/l2slot) # shared build slots on the swarm pods
BIN=$CARGO_TARGET_DIR/release/stw
if [ -z "${NOBUILD:-}" ]; then
  [ -e "$BIN" ] && find layers apps \( -name '*.slang' -o -name '*.rs' \) -newer "$BIN" -exec touch {} +
  CARGO_BUILD_JOBS=${JOBS:-3} $SLOT bash -c "cargo build --release -p stw-app && { [ -z \"${TESTS:-}\" ] || cargo test --release --no-run -p stw-terrain-micro --lib; }" 2>&1 | grep -E "^(error|warning)" -A12 | head -80
  [ "${PIPESTATUS[0]}" = 0 ] || { echo "BUILD FAILED"; exit 1; }
fi
export RAYON_NUM_THREADS=${RAYON_NUM_THREADS:-6}
FULL="--trees --grass --shrubs --rock --forest --materials analytic"
declare -A POSE=(
  [near]=40.6566,-111.7722,95,-10:20:50 [mid]=40.6575,-111.7765,100,5:120:45 [air]=40.6560,-111.7900,95,-8:300:45
  [slab]=40.6570,-111.7745,100,0:40:45
)
for v in $VIEWS; do
  n=${v%%=*}
  if [ "$v" = vv014 ]; then
    read -r -a A <<< "$(python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['vv014'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s --aod %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'],v['aod550']))")"
  else
    p=${v#*=}; [ "$p" = "$v" ] && p=${POSE[$v]}
    IFS=: read -r s e f <<< "$p"
    A=(--stand "$s" --eye "$e" --fov "$f" --utc "${UTC:-2012-06-25T23:00}")
  fi
  for m in $MODES; do
    R=$RAW/$n-$m; mkdir -p "$R"
    STW_OUTCROP=$m STW_OUTCROP_LOG=1 tools/gpu-lock --shared timeout 400 "$BIN" --headless --no-hud --shots 0 --shots-dir "$R" --warm "${WARM:-120}" "${A[@]}" $FULL "$@" > "$R/log.txt" 2>&1 \
      || { echo "FAIL $n-$m"; grep -m3 -iE "error|panic" -A6 "$R/log.txt" | cut -c1-500; tail -3 "$R/log.txt" | cut -c1-400; continue; }
    python3 -c "from PIL import Image; Image.open('$R/shot-00000.ppm').save('$OUT/$n-$m.jpg', quality=93)" && echo "ok $n-$m"
    grep "outcrop:" "$R/log.txt" | tail -1; grep -E "^ *outcrop |outcrop  " "$R/log.txt" | tail -2
  done
done
if [ -n "${TESTS:-}" ]; then
  STW_SKIP_GPU=1 cargo test --release -p stw-terrain-micro --lib outcrop -- --nocapture 2>&1 | grep -vE "Compiling|^$" | tail -40
fi
