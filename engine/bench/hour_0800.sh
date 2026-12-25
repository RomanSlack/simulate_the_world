#!/bin/bash
# Clear sky, sky light on slopes with and without its direction (STW_SLOPE_SKY), one binary: the
# vv014 pose and olympus-air at 08:00 MDT on 15 July 2026 (sun 18.7 deg, behind the range), and
# vv014 at 13:58 (sun 70). Runs on the pod: bench/hour_0800.sh OUT_DIR [extra stw flags]
# Raw dumps stay in $RAW; OUT_DIR gets NAME.jpg and hour_0800.txt (bench/hour_0800.py).
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
RAW=${RAW:-/root/hour-0800-raw}; BIN=$CARGO_TARGET_DIR/release/stw
F="--materials analytic --trees --forest --rock --shrubs --grass"
one() { # name, slope sky 0 or 1, flags...
  local n=$1 s=$2; shift 2; mkdir -p "$RAW/$n"
  local e=(env STW_DUMP_LIGHT=1); [ "$s" = 1 ] && e+=(STW_SLOPE_SKY=1)
  "${e[@]}" tools/gpu-lock --shared timeout 240 "$BIN" --headless --no-hud --shots 0 --shots-dir "$RAW/$n" --warm "${WARM:-400}" $F "$@" > "$OUT/$n.log" 2>&1 \
    || { echo "FAIL $n: $(tail -2 "$OUT/$n.log" | cut -c1-300)"; return; }
  python3 bench/hour_0800.py "$RAW/$n" "$OUT/$n" | tee -a "$OUT/hour_0800.txt"
}
for v in ${VIEWS:-vv014 olympus-air noon}; do
  T=2026-07-15T14:00
  case $v in
    vv014) P="--stand 40.684627,-111.797970,145.630,14.640 --eye 5 --fov 16.2 --size 1920x1285" ;;
    noon) P="--stand 40.684627,-111.797970,145.630,14.640 --eye 5 --fov 16.2 --size 1920x1285"; T=2026-07-15T19:58 ;;
    vv001) P="--stand 40.604731,-111.934960,69.551,-0.1 --eye 1.7 --fov 11.679 --size 1920x1440" ;;
    olympus-air) P="--stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45" ;;
  esac
  one "$v-off" 0 --utc $T $P "$@"
  one "$v-on" 1 --utc $T $P "$@"
done
