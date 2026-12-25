#!/bin/bash
# Pictures of one binary at the tree species' views, one after the other; then pairs.
#   species_pair.sh shoot BIN OUT "VIEWS"     species_pair.sh pair OUT_A OUT_B OUT "LABEL_A" "LABEL_B" "VIEWS"
set -uo pipefail
. bench/swarm_pose.sh
at() {
  case $1 in
    cecret) echo "--stand 40.5729,-111.6224,170,2 --utc 2012-07-15T19:00";;
    islands) echo "--stand 40.579995,-111.61504,200,-8 --utc 2012-07-15T19:00";;
    blanche) echo "--scene blanche-golden";;
    front) echo "--stand 40.695330,-111.858450,8,14 --utc 2012-06-25T21:00";;
    side) echo "--stand 40.695543,-111.857900,275,12 --utc 2012-06-25T21:00";;
    near15) echo "--stand 40.695700,-111.858399,180,20 --utc 2012-06-25T21:00";;
    fir) echo "--stand 40.6245,-111.7230,160,8 --utc 2012-07-15T19:00";;
    *) pose "$1";;
  esac
}
if [ "$1" = shoot ]; then
  BIN=$2 OUT=$(realpath -m "$3")
  for n in $4; do
    d=$OUT/raw/$n; mkdir -p "$d"
    tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots 0 --shots-dir "$d" --warm "${WARM:-120}" --size "${SIZE:-1600x1000}" $FULL $(at "$n") > "$d/log.txt" 2>&1 || { echo "FAIL $n: $(tail -3 "$d/log.txt" | cut -c1-300)"; continue; }
    python3 -c "from PIL import Image; Image.open('$d/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && echo "ok $n $(grep -ahE 'conifers,|crowns,|WARNING' "$d/log.txt" | tr '\n' ' ' | cut -c1-330)"
  done
else
  python3 - "$@" <<'PY'
import sys
from PIL import Image, ImageDraw
_, _, a, b, out, la, lb, views = sys.argv
import os; os.makedirs(out, exist_ok=True)
for v in views.split():
    if not (os.path.exists(f"{a}/{v}.jpg") and os.path.exists(f"{b}/{v}.jpg")): print("missing", v); continue
    im = [Image.open(f"{d}/{v}.jpg") for d in (a, b)]
    w, h = im[0].size
    s = Image.new("RGB", (w, 2 * h))
    for k, (i, l) in enumerate(zip(im, (la, lb))):
        s.paste(i, (0, k * h)); ImageDraw.Draw(s).text((12, k * h + 10), f"{v}: {l}", fill=(255, 255, 0))
    s.save(f"{out}/pair-{v}.jpg", quality=82); print("pair", v)
PY
fi
