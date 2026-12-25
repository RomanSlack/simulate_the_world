#!/bin/bash
# Close and mid-range grass views (swarm lane grass). On the pod:
#   STW_REMOTE_WT=/root/wt tools/remote bench/grass_views.sh OUT_DIR "view view ..." [stw flags]
set -uo pipefail
OUT=$(realpath -m "$1"); V=$2; shift 2; mkdir -p "$OUT"
# Not the shaders: tools/remote copies newer files back and would undo edits made meanwhile.
if [ -z "${NOBUILD:-}" ]; then
  touch layers/grass/build.rs apps/stw/build.rs
  CARGO_BUILD_JOBS=6 cargo build --release -p stw-app 2>&1 | grep -E "^error|panicked|error\[|\.slang\(" -A8 && exit 1
fi
RAW=${RAW:-$OUT/raw} # raw frames and logs; every run writes over the last
BIN=$CARGO_TARGET_DIR/release/stw
export STW_TERRAIN_PAGES=${STW_TERRAIN_PAGES:-$STW_DATA/derived/terrain/v4}
P=40.701214,-111.858794
F=${FLAGS:---clouds --trees --grass --shrubs --rock --forest --materials analytic}
F="$F --utc ${UTC:-2012-06-25T21:00}"
one() {
  local v=$1 A; shift
  case $v in
    ground) A="--stand $P,156,-35";;
    owner) A="--stand $P,156,2";;
    feet) A="--stand $P,156,-50 --eye 0.9 --fov 45";;
    knee) A="--stand $P,120,-14 --eye 0.7 --fov 50";;
    walk) A="--stand $P,156,-14";;
    mid) A="--stand $P,156,-2.2 --fov 14";;
    back) A="--stand $P,336,-10";;
    *) echo "unknown $v"; return;;
  esac
  mkdir -p "$RAW/$v"
  local try ok=0
  for try in 1 2 3 4; do # other lanes share the GPU: a full card gives a black frame, so try again
    tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$RAW/$v" --warm "${WARM:-120}" $F $A "$@" > "$RAW/$v/log.txt" 2>&1 || { echo "FAIL $v"; tail -4 "$RAW/$v/log.txt"; return; }
    grep -q "Out of Memory" "$RAW/$v/log.txt" || { ok=1; break; }
    sleep 12
  done
  [ $ok = 1 ] || { echo "OOM $v"; return; }
  python3 -c "from PIL import Image; Image.open('$RAW/$v/shot-00000.ppm').save('$OUT/$v.jpg', quality=92)" && echo "ok $v"
}
for v in $V; do
  while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-3}" ]; do wait -n; done
  one "$v" "$@" &
done
wait
