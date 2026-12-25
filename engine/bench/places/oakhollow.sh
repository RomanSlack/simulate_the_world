#!/bin/bash
# Oak hollow at the mouth of Neffs Canyon (40.6774,-111.774, 1,720 to 1,800 m): closed Gambel oak
# and bigtooth maple, seen from inside. Runs on the pod, after a build:
#   STW_REMOTE_WT=/root/wt tools/remote bench/places/oakhollow.sh OUT ["under edge across"] [stw flags...]
# CLOUDS= (empty: clear sky), WARM frames (120), SIZE (1600x1000), UTC (20 June, 13:30 MDT). All poses lie within 250 m and
# come from one start; STW_BIN names another binary.
set -uo pipefail
OUT=$(realpath -m "$1"); LIST=${2:-under edge across}; shift; shift; mkdir -p "$OUT"
RAW=${STW_RAW:-/dev/shm/oakhollow}/$(basename "$OUT")-$$; mkdir -p "$RAW" # frames stay out of the synced tree
BIN=${STW_BIN:-$CARGO_TARGET_DIR/release/stw}
pose() {
  case $1 in                                          # name:lat,lon,heading,pitch:eye:fov
    under)  echo "under:40.67731,-111.77376,100,2:1.65:65" ;;    # inside the thicket, up the hollow
    roof)   echo "roof:40.67731,-111.77376,100,55:1.65:75" ;;    # the crowns from below
    floor)  echo "floor:40.67731,-111.77376,100,-50:1.65:55" ;;  # stems' feet and litter
    edge)   echo "edge:40.67614,-111.77376,345,-2:1.65:55" ;;    # from the dry meadow south of it, sun behind, to the thicket's edge
    across) echo "across:40.67841,-111.77430,165,-12:1.65:55" ;;  # from the open north slope down over the hollow
    *) echo "unknown view $1" >&2 ;;
  esac
}
P=""; for v in $LIST; do P="$P$(pose "$v");"; done
FIRST=${P%%;*}; IFS=: read -r _ AT EYE FOV <<< "$FIRST"
timeout 1500 tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots 0 --shots-dir "$RAW" --warm "${WARM:-120}" \
  --size "${SIZE:-1600x1000}" --stand "$AT" --eye "$EYE" --fov "$FOV" --poses "$P" --utc "${UTC:-2012-06-20T19:30}" \
  ${CLOUDS---clouds} --trees --grass --shrubs --rock --forest --materials analytic "$@" > "$OUT/log.txt" 2>&1 || { tail -5 "$OUT/log.txt"; exit 1; }
grep -E "wgpu error|panicked|Out of Memory|WARNING" "$OUT/log.txt"
for p in "$RAW"/*-shot-00000.ppm; do
  python3 -c "import sys; from PIL import Image; Image.open(sys.argv[1]).save(sys.argv[2], quality=92)" "$p" "$OUT/$(basename "${p%-shot-00000.ppm}").jpg" && echo "ok $(basename "$p")"
done
