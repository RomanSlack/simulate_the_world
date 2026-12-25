#!/bin/bash
# Lake pictures and pass times with the old lookups (a, a2) and the lean ones (b), one binary.
# Runs on the pod: STW_REMOTE_WT=/root/wt tools/remote bench/water_lean.sh OUT_DIR ["shore far rim gsl"]
# Fixed exposure, no clouds (they differ from run to run). a2 repeats a: the noise floor.
# Shared GPU lock, so times are indicative only.
set -uo pipefail
OUT=$(realpath -m "$1"); BIN=$CARGO_TARGET_DIR/release/stw
pose() {
  case $1 in
    shore) echo "--stand 40.60610,-111.69310,151,-1 --fov 56 --utc 2012-06-25T17:00 --exif 8,0.0025,100";;
    rim)   echo "--stand 40.60640,-111.69290,150,-9 --eye 8 --fov 50 --utc 2012-06-25T17:00 --exif 8,0.0025,100";;
    far)   echo "--stand 40.60800,-111.69480,148,-12 --eye 90 --fov 45 --utc 2012-06-25T17:00 --exif 8,0.0025,100";;
    gsl)   echo "--scene gsl-sunset --exif 8,0.0167,100";;
  esac
}
for p in ${2:-shore far rim gsl}; do
  for k in a a2 b; do
    d=$OUT/$k/$p; mkdir -p "$d"; [ $k = b ] && lean=1 || lean=0
    # shellcheck disable=SC2046
    tools/gpu-lock --shared timeout 240 env STW_LAKES_LEAN=$lean "$BIN" --headless --no-hud --size 1920x1080 --shots 0 --shots-dir "$d" \
      --warm "${WARM:-160}" $(pose "$p") --micro --rock --rivers --materials analytic --per-pass --stats "$d/stats.jsonl" > "$d/log.txt" 2>&1 || { echo "FAIL $k $p"; tail -3 "$d/log.txt"; }
  done
done
nvidia-smi --query-gpu=name,clocks.gr --format=csv,noheader
nice python3 bench/water_lean.py "$OUT"
