#!/bin/bash
# Snow lay and creek bedform poses (scout-snowwater). Runs on the pod:
#   STW_REMOTE_WT=/root/wt tools/remote bench/snowwater_set.sh OUT_DIR "pose pose..." [extra stw flags...]
# Shared GPU lock, no timing claims. STW_SNOW_LAY=0 gives the old snow cover for A/B.
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
POSES=$1; shift
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--clouds --trees --grass --shrubs --rock --forest --micro --rivers --materials analytic --taa on"
J=2012-06-25T17:00
flags() {
  case $1 in
    creek)    echo "--stand 40.622856,-111.755110,102,-14 --fov 55 --utc $J";;
    trib)     echo "--stand 40.617388,-111.682352,99,-23 --fov 52 --utc $J";;
    drop)     echo "--stand 40.603872,-111.700038,112,-28 --fov 62 --utc $J";;
    snowlow)  echo "--stand 40.701214,-111.858794,140,-1 --fov 30 --utc 2026-12-07T17:30 --snow";;
    snowhigh) echo "--stand 40.60640,-111.69290,150,3 --eye 3 --fov 55 --utc 2026-12-07T18:00 --snow";;
    snowair)  echo "--stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2026-12-07T21:30 --snow";;
    snowmay)  echo "--stand 40.60640,-111.69290,150,3 --eye 3 --fov 55 --utc 2012-05-10T18:00 --snow";;
    *) echo "";;
  esac
}
for p in $POSES; do
  while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-2}" ]; do wait -n; done
  (
    mkdir -p "$OUT/raw/$p"
    # shellcheck disable=SC2046
    tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$p" --warm "${WARM:-120}" --size "${SIZE:-1600x900}" $(flags "$p") $FULL "$@" > "$OUT/raw/$p/log.txt" 2>&1 \
      || { echo "FAIL $p: $(tail -3 "$OUT/raw/$p/log.txt" | tr '\n' ' ' | cut -c1-500)"; exit; }
    python3 -c "from PIL import Image; Image.open('$OUT/raw/$p/shot-00000.ppm').save('$OUT/$p.jpg', quality=92)" && rm -f "$OUT/raw/$p/"*.ppm && echo "ok $p"
    grep -h "lay field" "$OUT/raw/$p/log.txt"
  ) &
done
wait
