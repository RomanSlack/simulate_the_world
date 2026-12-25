#!/bin/bash
# Review set of the view-ridge lane: flying 50 to 800 m from the mountains, stills and 1 second steps.
# STW_REMOTE_WT=/root/wt tools/remote bench/view_ridge.sh OUT_DIR [extra stw flags...]
# ONLY="air crest0" picks views; WARM (default 120); BIN picks another binary. Writes OUT_DIR/<name>.jpg.
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
[ -n "${NOBUILD:-}" ] || cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning: unused)" -A8
[ "${PIPESTATUS[0]}" = 0 ] || { echo "BUILD FAILED"; exit 1; }
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
one() { # name, flags...
  local n=$1; shift
  case " ${ONLY:-$n} " in *" $n "*) ;; *) return ;; esac
  mkdir -p "$OUT/raw/$n"
  tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" $FULL "$@" > "$OUT/raw/$n/log.txt" 2>&1 \
    || { echo "FAIL $n: $(tail -2 "$OUT/raw/$n/log.txt" | tr '\n' ' ' | cut -c1-400)"; return; }
  ! grep -q "wgpu error" "$OUT/raw/$n/log.txt" || { echo "GPU ERROR $n"; return; }
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && rm -f "$OUT/raw/$n/"*.ppm && echo "ok $n"
}
par() { while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-3}" ]; do wait -n; done; }
T="--utc 2012-06-26T00:30"
par; one air      --stand 40.6560,-111.7900,95,-8   --eye 300 --fov 45 $T "$@" &
par; one close    --stand 40.6560,-111.7790,95,-5   --eye 120 --fov 45 $T "$@" &
par; one canyon   --stand 40.6265,-111.7560,100,-6  --eye 220 --fov 50 $T "$@" &
# ridge crest: 35 m/s along the crest, three frames 1 second apart
par; one crest0   --stand 40.65300,-111.76800,120,-12 --eye 80 --fov 50 $T "$@" &
par; one crest1   --stand 40.65284,-111.76764,120,-12 --eye 80 --fov 50 $T "$@" &
par; one crest2   --stand 40.65268,-111.76728,120,-12 --eye 80 --fov 50 $T "$@" &
wait
