#!/bin/bash
# Crown-lighting stills (trees-broadleaf-0004), on the pod: tools/remote layers/trees-broadleaf/tools/crown_shots.sh OUT [names...]
# Each view renders twice: the shaded frame and a tree mask (STW_TREE_DEBUG=1, trees flat red),
# so tools/crown_stats.py can measure crowns. PNGs only (ppm removed); keep OUT under $STW_DATA
# and bring it back with STW_PULL_DATA. MASK_FROM=DIR skips masks already rendered there;
# STW_TREE_EXP passes through (A/B bits, broadleaf.slang exp_off). Owner flags as tools/valley-view-live.
set -euo pipefail
OUT=$(realpath -m ${1:?out dir}); shift
WANT=" ${*:-all} "
cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A8 || true
BIN=$CARGO_TARGET_DIR/release/stw
mkdir -p "$OUT"
shot() { # name stand time-flags...
  local n=$1 st=$2; shift 2
  case "$WANT" in *" all "*|*" $n "*) ;; *) return 0 ;; esac
  for m in shade mask; do
    local d="$OUT/$n/$m"
    [ $m = mask ] && [ -n "${MASK_FROM:-}" ] && [ -f "$MASK_FROM/$n/mask/shot.png" ] && continue
    mkdir -p "$d"
    local dbg=0; [ $m = mask ] && dbg=1
    STW_TREE_DEBUG=$dbg tools/gpu-lock --shared timeout -k 10 300 "$BIN" --headless --no-hud --stand "$st" "$@" \
      --clouds --trees --grass --materials analytic --warm ${WARM:-400} --shots 0 --shots-dir "$d" > "$d/log.txt" 2>&1 || echo "$n/$m failed"
    [ -f "$d/shot-00000.ppm" ] && python3 -c "import sys; from PIL import Image; Image.open(sys.argv[1]).save(sys.argv[2])" "$d/shot-00000.ppm" "$d/shot.png" && rm "$d/shot-00000.ppm"
  done
}
U="--utc 2012-06-25T21:00"
G="--date 2012-06-25 --at golden"
shot owner     40.701214,-111.858794,156,2 $U
shot creek     40.6972,-111.8597,190,2 $U
shot creeknear 40.6961,-111.8612,195,2 $U
shot creek_g   40.6972,-111.8597,190,2 $G
shot creek_back 40.6972,-111.8597,${BACK_H:-290},2 $G
shot owner_back 40.701214,-111.858794,${BACK_H:-290},2 $G
