#!/bin/bash
# The same places through autumn (proposed ADR 0130): one row per place, one column per date.
# Pod: STW_REMOTE_WT=/root/wt tools/remote bench/autumn.sh OUT_DIR "DATE ..." "PLACE ..." [stw flags]
# Shared GPU lock, no timing claims. Writes OUT_DIR/<place>-<date>.jpg.
set -uo pipefail
OUT=$(realpath -m "$1"); DATES=$2; PLACES=$3; shift 3; mkdir -p "$OUT"
[ -n "${BIN:-}" ] || BIN=$CARGO_TARGET_DIR/release/stw
place() {
  case $1 in
    valley)   echo "--stand 40.701214,-111.858794,156,2" ;;                 # owner pose
    trees)    echo "--stand 40.701214,-111.858794,200,1 --fov 15" ;;        # cottonwoods along the water
    foothill) echo "--stand 40.701214,-111.858794,95,4 --fov 14" ;;         # oak and maple on the front
    grandeur) echo "--stand 40.7235,-111.7010,250,-6 --eye 220 --fov 38" ;;  # Commons photo, 2019-10-11
    olympus)  echo "--stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45" ;;
    aspen)    echo "--stand 40.6420,-111.6050,170,-14 --eye 250 --fov 45" ;; # Big Cottonwood
    high)     echo "--stand 40.6600,-111.8300,110,-28 --eye 9000 --fov 45" ;;
    grove)    echo "--stand 40.6953,-111.8553,156,-14" ;;                       # among the cottonwoods at the creek
    steppe)   echo "--stand 40.7630,-111.8180,120,-6" ;;                      # sagebrush and rabbitbrush on the bench
    oakwood)  echo "--stand 40.7235,-111.7010,250,-8" ;;                      # inside the oak and maple brush
    sat)      echo "--stand 40.6400,-111.7000,0,-89 --eye 60000 --fov 40" ;;
  esac
}
# one PLACE DATES [flags]: the dates of a place one after the other in one short lock hold
one() {
  local p=$1 ts=$2 t; shift 2
  for t in $ts; do
    local n=$p-$t d=$OUT/raw/$p-$t u=$t; mkdir -p "$d"
    [[ $t == *T* ]] || u=${t}T19:00
    timeout 150 "$BIN" --headless --no-hud --shots 0 --shots-dir "$d" --warm "${WARM:-120}" --size "${SIZE:-1600x900}" \
      $(place "$p") --utc "$u" --trees --grass --shrubs --rock --forest --materials analytic $([[ $t == *-10-20* ]] && echo --snow) "$@" > "$d/log.txt" 2>&1 \
      || { echo "FAIL $n: $(tail -n 2 "$d/log.txt" | tr '\n' ' ' | cut -c1-300)"; continue; }
    python3 -c "from PIL import Image; Image.open('$d/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && rm -f "$d/"*.ppm && echo "ok $n"
  done
}
export -f one place; export OUT BIN WARM SIZE
for p in $PLACES; do
  while [ "$(jobs -rp | wc -l)" -ge 3 ]; do wait -n; done
  tools/gpu-lock --shared bash -c 'one "$@"' _ "$p" "$DATES" "$@" &
done
wait
