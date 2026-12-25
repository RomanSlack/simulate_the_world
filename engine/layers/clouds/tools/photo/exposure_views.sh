#!/usr/bin/env bash
# exposure_views.sh BINARY OUT: the views that judge cloud light and display together (looker 2, camera).
# Run on a pod, once per program, through $LOCK (default tools/gpu-lock). Reads STW_DUMP_LIGHT=4 for the
# raw buffers (display_replay.py). 400 warm frames: the sky light has not settled at 60.
set -u
B=$1 O=$2 P=40.701214,-111.858794 LOCK=${LOCK:-tools/gpu-lock}
F="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
r() {
    n=$1; shift; mkdir -p "$O/$n"
    STW_DUMP_LIGHT=4 $LOCK --shared timeout 200 "$B" --headless --no-hud --shots 0 --shots-dir "$O/$n" --warm 400 $F "$@" > "$O/$n/log.txt" 2>&1 || { echo "FAILED $n"; return; }
    python3 -c "from PIL import Image; Image.open('$O/$n/shot-00000.ppm').save('$O/$n.jpg', quality=90)"
    echo "$n $(grep -o 'light e_sun.*' "$O/$n/log.txt" | tail -1)"
}
r owner --stand $P,156,2 --utc 2012-06-25T21:00
r owner-lowsun --stand $P,120,4 --utc 2012-06-26T01:45
r valley-trees --stand $P,200,1 --fov 15 --utc 2012-06-25T21:00
r olympus-air --stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30
r snow --scene fresh-snow
r blanche --scene blanche-golden
r sun --stand $P,295,10 --utc 2012-06-26T01:55
