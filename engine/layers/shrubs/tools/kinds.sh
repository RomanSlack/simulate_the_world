#!/bin/bash
# Before and after of the kinds of shrub (ADR 0251) from one binary, on the pod through tools/remote.
# Usage: layers/shrubs/tools/kinds.sh OUT "near30 vv014 ..." [extra stw flags]. WARM=120 by default.
# Raw frames stay in /root/scratch; OUT gets one labelled JPG per view, plain oak left, kinds right.
set -uo pipefail
OUT=$(realpath -m "$1"); VIEWS=$2; shift 2
RAW=/root/scratch/col-shrubs/raw; mkdir -p "$OUT" "$RAW"
BIN=$CARGO_TARGET_DIR/release/stw
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
O=${OAK:-40.6700,-111.7900}
shot() { # name, kinds on, flags...
  local d=$RAW/$1-$2 on=$2; shift 2; mkdir -p "$d"
  STW_SHRUB_KINDS=$on tools/gpu-lock --shared timeout -k 5 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$d" --warm "${WARM:-120}" "$@" > "$d/log.txt" 2>&1 \
    || { echo "FAIL $d"; tail -4 "$d/log.txt"; return 1; }
  grep -iE "out of memory|warning --shrubs" "$d/log.txt"
  return 0
}
for v in $VIEWS; do
  case $v in
    near) a=(--stand "$O,110,-4" --eye 3 --fov 50 --utc 2012-06-26T00:30 $FULL) ;;
    near30) a=(--stand "$O,110,-12" --eye 25 --fov 50 --utc 2012-06-26T00:30 $FULL) ;;
    air) a=(--stand "$O,110,-15" --eye 120 --fov 45 --utc 2012-06-26T00:30 $FULL) ;;
    autumn) a=(--stand "$O,110,-12" --eye 25 --fov 50 --utc 2012-10-03T21:00 $FULL) ;;
    olympus-air) a=(--stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30 $FULL) ;;
    owner) a=(--stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00 $FULL) ;;
    owner-lowsun) a=(--stand 40.701214,-111.858794,120,4 --utc 2012-06-26T01:45 $FULL) ;;
    snow) a=(--scene fresh-snow $FULL) ;;
    blanche) a=(--scene blanche-golden $FULL) ;;
    vv*) a=($(python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$v'];p=v['pose'];W,H=v['size']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --size %dx%d --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],W,H,v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))") --trees --forest --rock --shrubs --materials analytic) ;;
    *) echo "no view $v"; continue ;;
  esac
  shot "$v" 0 "${a[@]}" "$@" && shot "$v" 1 "${a[@]}" "$@" || continue
  python3 - "$RAW/$v" "$OUT/$v.jpg" "$v" <<'P'
import sys
from PIL import Image, ImageChops, ImageDraw, ImageStat
a, b = (Image.open(f"{sys.argv[1]}-{k}/shot-00000.ppm").convert("RGB") for k in (0, 1))
d = ImageChops.difference(a, b)
m = lambda i: " ".join(f"{x:.2f}" for x in ImageStat.Stat(i).mean)
print(sys.argv[3], "mean before", m(a), "after", m(b), "mean abs difference", m(d))
s = Image.new("RGB", (a.width * 2 + 8, a.height), "white")
s.paste(a, (0, 0)); s.paste(b, (a.width + 8, 0))
t = ImageDraw.Draw(s)
for x, w in ((0, "before: all oak"), (a.width + 8, "after: kinds (ADR 0251)")):
    t.rectangle((x, 0, x + 260, 22), fill="black"); t.text((x + 6, 5), f"{sys.argv[3]}  {w}", fill="white")
s.save(sys.argv[2], quality=88)
P
done
