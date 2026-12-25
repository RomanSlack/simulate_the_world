#!/bin/bash
# Loose-rock review poses, 2 km down to 1 m (terrain-micro, ADR 0112).
# Pod: STW_REMOTE_WT=/root/wt tools/remote layers/terrain-micro/tools/boulder_views.sh OUT "view view" [stw flags]
# NOBUILD=1 skips the build. Views are defined below; "at:NAME:LAT,LON,HEAD,PITCH:EYE:FOV" adds a free pose.
set -uo pipefail
export CARGO_TARGET_DIR=${BOULDERS_TARGET:-/root/target/boulders-x} # /dev/shm on the pod is noexec
OUT=$(realpath -m "$1"); VIEWS=$2; shift 2; mkdir -p "$OUT"
if [ -z "${NOBUILD:-}" ]; then
  [ -e "$CARGO_TARGET_DIR/release/stw" ] && find layers apps -name '*.slang' -newer "$CARGO_TARGET_DIR/release/stw" -exec touch {} +
  CARGO_BUILD_JOBS=4 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A12 | head -80
  [ "${PIPESTATUS[0]}" = 0 ] || { echo "build failed"; exit 1; }
fi
export RAYON_NUM_THREADS=${RAYON_NUM_THREADS:-6}
BIN=$CARGO_TARGET_DIR/release/stw
FULL="--trees --grass --shrubs --rock --forest --materials analytic"
pose() { # NAME:LAT,LON,HEADING,PITCH:EYE:FOV
  case $1 in
    at:*) echo "${1#at:}" ;;
    summit) echo summit:40.6563,-111.7722,60,-8:1.7:55 ;;
    gully) echo gully:40.6575,-111.7765,100,5:120:45 ;;
    # on the talus under the Olympus north cliffs, at eye level and at arm's length
    talus) echo talus:40.65909,-111.76706,235,-8:1.7:55 ;;
    stones) echo stones:40.65909,-111.76706,235,-38:1.2:50 ;;
    blocks) echo blocks:40.6016,-111.6898,150,-4:1.7:55 ;; # foot of a cliff above Lake Blanche
    fan) echo fan:40.65918,-111.76697,235,-14:40:50 ;;
    # Devils Castle above Cecret Lake (carbonate cliff, talus at its foot; photo ab082)
    castle) echo castle:40.5675,-111.6133,172,14:1.7:50 ;;
    castle-far) echo castle-far:40.5745,-111.6150,172,10:30:40 ;;
    # sunlit at 18:00 UTC: talus west of the Olympus summit, above Lake Blanche, above Cecret Lake
    west) echo west:40.64621,-111.77553,60,-6:1.7:55 ;;
    blanche) echo blanche:40.60069,-111.69003,150,-4:1.7:55 ;;
    blanche-toe) echo blanche-toe:40.6016,-111.6905,165,4:3:55 ;;
    cecret) echo cecret:40.56643,-111.61288,10,-12:1.7:55 ;;
    *) echo "unknown view $1" >&2; exit 1 ;;
  esac
}
# up to 4 poses per process: one start-up and one GPU slot, about a minute
batch() {
  local d=/root/bb2raw/$(date +%s)-$1 list= first= v p k; shift; mkdir -p "$d"
  for v in $1; do p=$(pose "$v") || return; list+="$p;"; first=${first:-$p}; done; shift
  IFS=: read -r _ p e f <<< "$first"
  for k in 1 2 3; do
    tools/gpu-lock --shared timeout 280 "$BIN" --headless --no-hud --stand "$p" --eye "$e" --fov "$f" --poses "$list" --shots 0 --shots-dir "$d" \
      --warm "${WARM:-120}" --utc "${UTC:-2012-06-25T22:30}" $FULL "$@" > "$d/log.txt" 2>&1 && ! grep -q "wgpu error" "$d/log.txt" && break
    echo "retry $d: $(tail -2 "$d/log.txt" | cut -c1-300)"; sleep 8
  done
  for v in "$d"/*.ppm; do
    [ -e "$v" ] || { echo "FAIL $d"; return; }
    n=$(basename "$v" -shot-00000.ppm)
    python3 -c "import sys; from PIL import Image; Image.open(sys.argv[1]).save(sys.argv[2], quality=92)" "$v" "$OUT/$n.jpg" && echo "ok $n"
  done
}
set -- "$@"; read -ra ALL <<< "$VIEWS"
for ((k = 0; k < ${#ALL[@]}; k += 4)); do batch "$k" "${ALL[*]:k:4}" "$@" & done
wait
