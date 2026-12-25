#!/bin/bash
# Motion set (README.md here): short headless flights, measured against themselves.
#   STW_REMOTE_WT=/root/wt tools/remote bench/motion/run.sh OUT_DIR [clip ...] [-- extra stw flags]
# Clips: dive approach valley ridge walk strafe (default all). Writes OUT_DIR/<clip>.mp4 (960 wide),
# <clip>.json (measure.py) and <clip>-events.jpg. SETTLED=0 skips the settled comparison, MP4=0 the video, UTC=... another time of day.
# Keep OUT_DIR outside the synced tree when another tools/remote call may run meanwhile.
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
CLIPS=(); while [ $# -gt 0 ] && [ "$1" != -- ]; do CLIPS+=("$1"); shift; done; [ $# -gt 0 ] && shift
[ ${#CLIPS[@]} -gt 0 ] || CLIPS=(dive approach valley ridge walk strafe)
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
T=${TMP_MOTION:-/dev/shm/motion-$(basename "$OUT")}; mkdir -p "$T"
# The Valley View profile (what --stand turns on), spelled out because paths do not get it.
FULL=(--clouds --clouds-profile valley-view --trees --grass --shrubs --rock --forest --materials analytic
  --sky-vis --near-shadows --aod 0.05 --wb scene --response dorf --no-vignetting --taa "${TAA:-on}" --utc "${UTC:-2012-06-25T21:00}")
one() {
  local n=$1 p=$2 r=$3 st=$4 shots=$5; shift 5
  local common=("$BIN" --headless --no-hud --path "$p" "${FULL[@]}" "$@")
  local s=$SECONDS REC=(--record "$T/$n.mp4"); [ "${MP4:-1}" = 1 ] || REC=()
  STW_WARM_START=1 STW_RECORD_CRF=18 STW_MOTION_DUMP="$T/$n" tools/gpu-lock --shared timeout 400 "${common[@]}" --once --frames "$r" --step "$st" --record-fps $(((100 + st - 1) / st)) \
    "${REC[@]}" > "$OUT/$n.log" 2>&1 || { echo "FAIL $n: $(tail -2 "$OUT/$n.log" | cut -c1-300)"; return; }
  local rs=$((SECONDS - s))
  if [ "${SETTLED:-1}" = 1 ]; then
    mkdir -p "$T/$n-settled"
    tools/gpu-lock --shared timeout 200 "${common[@]}" --shots "$shots" --shots-dir "$T/$n-settled" --warm 48 > "$OUT/$n-settled.log" 2>&1 || echo "FAIL $n settled"
  fi
  nice python3 bench/motion/measure.py "$T/$n" "$OUT/$n" && [ "${MP4:-1}" = 1 ] && ffmpeg -loglevel error -y -i "$T/$n.mp4" -vf scale=960:-2 -crf 25 -preset fast "$OUT/$n.mp4"
  [ "${KEEP:-0}" = 1 ] || rm -rf "$T/$n".* "$T/$n-settled"
  echo "$n: recorded in ${rs} s, total $((SECONDS - s)) s"
}
D=bench/motion
for c in "${CLIPS[@]}"; do
  while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-2}" ]; do wait -n; done
  case $c in
    dive)     one dive dive-orbit-to-valley-wgs84 2200:4278 6 2600,3000,3400,3800,4100,4270 "$@" & ;;
    approach) one approach olympus 3000:3700 2 3200,3400,3600 "$@" & ;;
    valley)   one valley olympus 600:1200 2 700,900,1100 "$@" & ;;
    ridge)    one ridge $D/ridge.path.toml 500:1200 2 600,900,1190 "$@" & ;;
    walk)     one walk $D/walk.path.toml 0:700 2 200,330,376,420,560,690 "$@" & ;;
    strafe)   one strafe $D/strafe.path.toml 0:600 2 200,400,590 "$@" & ;;
    brush)    one brush $D/brush.path.toml 200:600 5 300,500 "$@" & ;;
    woods)    one woods $D/woods.path.toml 350:700 4 400,600 "$@" & ;;
    # short cuts for A/B loops on one fault
    cshadow)  one cshadow olympus 3084:3500 2 3400 "$@" & ;;
    smoke)    one smoke olympus 3230:3400 2 3300 "$@" & ;; # one publish, 85 frames: does this build run at all
    *) echo "unknown clip $c" ;;
  esac
done
wait
python3 bench/motion/measure.py --table "$OUT"
