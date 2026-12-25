#!/bin/bash
# Transfer test: Great Salt Lake, south and east shore (lane place-saltlake). Runs on the pod:
#   STW_REMOTE_WT=/root/wt tools/remote bench/places/saltlake.sh OUT_DIR "pose pose..." [extra stw flags...]
# The lake stands at its natural June level, 4,207.8 ft: most of today's mud flats are under water here.
# One process per view, one after the other, shared GPU lock, no timing claims. Raw images stay on the pod.
set -uo pipefail
NAME=$1; shift
OUT=$(realpath -m "$NAME"); RAW=/root/scratch/place-saltlake/raw/$(basename "$NAME"); mkdir -p "$OUT" "$RAW"
POSES=$1; shift
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
pose() { # lat,lon,heading,pitch eye fov utc
  case $1 in
    ground) echo 40.7375,-112.1936,8,0 1.7 45 2012-06-25T21:00;;    # south beach, water 40 m ahead, Antelope Island 14 km off
    flat)   echo 40.7770,-112.1358,40,-3 1.7 55 2012-06-25T21:00;;   # mud flat, slope below 0.1 percent
    mid)    echo 40.7770,-112.1400,75,-8 40 55 2012-06-25T21:00;;    # shoreline across the lidar survey seam at 112.1274 W
    wide)   echo 40.7000,-112.2000,10,-6 300 55 2012-06-25T21:00;;   # north end of the Oquirrhs over the south arm
    lowsun) echo 40.7375,-112.1936,300,0 1.7 45 2012-06-26T02:35;;   # the same beach, sun 4 degrees up
    east)   echo 41.04417,-112.03302,245,0 1.7 45 2012-06-25T21:00;; # Syracuse shore towards Antelope Island (12 m terrain, no ecology page)
    island) echo 41.0520,-112.2350,90,-1 1.7 45 2012-06-25T21:00;;   # north end of Antelope Island towards the Wasatch
    *) return 1;;
  esac
}
bad=0
for n in $POSES; do
  read -r st eye fov utc <<< "$(pose "$n")" || { echo "no pose $n"; bad=1; continue; }
  d=$RAW/$n-$(date +%H%M%S); mkdir -p "$d"
  tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots 0 --shots-dir "$d" --warm "${WARM:-120}" \
    --stand "$st" --eye "$eye" --fov "$fov" --utc "$utc" $FULL "$@" > "$d/log.txt" 2>&1
  python3 -c "from PIL import Image; Image.open('$d/shot-00000.ppm').save('$OUT/$n.jpg', quality=90)" 2>/dev/null && echo "ok $n" \
    || { echo "FAIL $n: $(tail -2 "$d/log.txt" | tr '\n' ' ' | cut -c1-300)"; bad=1; }
done
exit $bad
