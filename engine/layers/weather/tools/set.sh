#!/bin/bash
# Local-weather review views from the live engine (ADR 0110).
#   tools/remote layers/weather/tools/set.sh OUT_DIR [view,view,...|all] [extra stw flags]
# W=,wet=0 adds overrides to the storm views. Shared GPU lock, three at a time, no timing claims. WARM frames default to 120.
set -uo pipefail
OUT=$(realpath -m "$1"); WANT=$2; shift 2; mkdir -p "$OUT/raw"
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
P=40.701214,-111.858794
LIST=$(mktemp); trap 'rm -f "$LIST"' EXIT
# Views are collected first. Then each of three queue slots renders up to four in
# one hold, because on a full pod every single hold can wait ten minutes.
one() { local n=$1; shift
  [[ $WANT == all || ,$WANT, == *,$n,* ]] || return 0
  printf '%s %s\n' "$n${TAG:-}" "$*" >> "$LIST"
}
render() { # reads "name flags..." lines
  while read -r n flags; do
    mkdir -p "$OUT/raw/$n"
    timeout "${LIMIT:-280}" "${BIN:-$CARGO_TARGET_DIR/release/stw}" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" $FULL $flags > "$OUT/raw/$n/log.txt" 2>&1 < /dev/null \
      && python3 -c "
from PIL import Image; import glob, os
for f in glob.glob('$OUT/raw/$n/*.ppm'): Image.open(f).save('$OUT/' + (os.path.basename(f)[:-15] or '$n') + '.jpg', quality=92)" && echo "ok $n" \
      || { echo "FAIL $n"; grep -v "^ " "$OUT/raw/$n/log.txt" | tail -4 | cut -c1-400; }
    grep -A6 -m1 "Validation Error\|wgpu error" "$OUT/raw/$n/log.txt" | cut -c1-300
    rm -f "$OUT/raw/$n/"*.ppm
  done
}
export -f render; export OUT FULL WARM BIN
X=("$@")
lapse() { # name, shots, flags: several instants of one storm or dawn from one process
  local n=$1 shots=$2; shift 2
  [[ $WANT == all || ,$WANT, == *,$n,* ]] || return 0
  while [ "$(jobs -rp | wc -l)" -ge 3 ]; do wait -n; done
  { mkdir -p "$OUT/raw/$n"
    tools/gpu-lock --shared timeout 170 "$CARGO_TARGET_DIR/release/stw" --headless --no-hud --shots "$shots" --shots-dir "$OUT/raw/$n" --warm 60 $FULL "$@" > "$OUT/raw/$n/log.txt" 2>&1
    python3 -c "
from PIL import Image; import glob
for f in sorted(glob.glob('$OUT/raw/$n/*.ppm')): Image.open(f).save('$OUT/$n-'+f[-9:-4]+'.jpg', quality=90)"
    ls "$OUT/$n-"*.jpg > /dev/null && echo "ok $n" || tail -3 "$OUT/raw/$n/log.txt" | cut -c1-300
    rm -f "$OUT/raw/$n/"*.ppm; } &
}
one fog-owner --stand $P,120,4 --fov 50 --utc 2012-10-25T14:10 --weather fog=0.8,haze=1 "${X[@]}"
# The defaults, as the owner meets them. Add --weather off for the other half of each pair.
one dawn-owner --stand $P,120,4 --fov 50 --utc 2012-06-25T12:40 "${X[@]}"
one dawn-valley --stand $P,300,2 --fov 50 --utc 2012-06-25T12:40 "${X[@]}"
one dawn-october --stand $P,120,4 --fov 50 --utc 2012-10-25T14:20 "${X[@]}"
one inversion --stand $P,156,2 --utc 2013-01-23T18:00 --snow "${X[@]}"
one inversion-above --stand 40.6560,-111.7900,290,-8 --eye 500 --fov 55 --utc 2013-01-23T18:00 --snow "${X[@]}"
one snow --scene fresh-snow "${X[@]}"
one storm-snow --stand $P,120,4 --fov 50 --utc 2026-12-07T22:50 --snow --weather "storm${W:-}" "${X[@]}"
one dry-close --stand $P,156,-35 --utc 2012-06-26T01:10 --weather "storm${W:-}" "${X[@]}"
one fog-above --stand 40.6560,-111.7900,290,-8 --eye 500 --fov 55 --utc 2012-10-25T15:00 --weather fog=1,haze=1 "${X[@]}"
one mist-canyon --stand 40.6560,-111.7710,148,-6 --eye 500 --fov 45 --utc 2012-06-26T01:00 --weather mist=1,wet=0.6 "${X[@]}"
# The storm from the valley, a bench, and north along the range, from one start.
one storms --stand $P,120,4 --poses "storm-owner:$P,120,4:1.7:50;storm-valley:40.6560,-111.7900,235,-3:300:55;storm-ksl:40.6660,-111.7850,318,1:160:48" --utc 2012-06-25T23:15 --weather "storm${W:-}" "${X[@]}"
one storms-dry --stand $P,120,4 --poses "dry-owner:$P,120,4:1.7:50;dry-valley:40.6560,-111.7900,235,-3:300:55;dry-ksl:40.6660,-111.7850,318,1:160:48" --utc 2012-06-25T23:15 --weather storm,wet=0 "${X[@]}"
one storm-owner --stand $P,120,4 --fov 50 --utc 2012-06-25T23:15 --weather "storm${W:-}" "${X[@]}"
one storm-valley --stand 40.6560,-111.7900,235,-3 --eye 300 --fov 55 --utc 2012-06-25T23:15 --weather "storm${W:-}" "${X[@]}"
one storm-ksl --stand 40.6660,-111.7850,318,1 --eye 160 --fov 48 --utc 2012-06-25T23:40 --weather "storm${W:-}" "${X[@]}"
one storm-late --stand 40.6560,-111.7900,300,-3 --eye 300 --fov 55 --utc 2012-06-26T01:10 --weather "storm${W:-}" "${X[@]}"
lapse day-ksl 0,80,160,240,320,399 --stand 40.6660,-111.7850,318,1 --eye 160 --fov 48 --utc 2012-06-25T18:00 --time-lapse 2012-06-26T02:00,4 --weather "storm${W:-}" "${X[@]}"
lapse day-owner 0,80,160,240,320,399 --stand $P,120,4 --fov 50 --utc 2012-06-25T18:00 --time-lapse 2012-06-26T02:00,4 --weather "storm${W:-}" "${X[@]}"
lapse dawn-above 0,80,160,240,320,399 --stand 40.6560,-111.7900,290,-8 --eye 500 --fov 55 --utc 2012-10-25T12:30 --time-lapse 2012-10-25T17:30,4 --weather fog=1,haze=1 "${X[@]}"
split -l 4 "$LIST" "$LIST."
for f in "$LIST".*; do
  while [ "$(jobs -rp | wc -l)" -ge 3 ]; do wait -n; done
  tools/gpu-lock --shared bash -c render < "$f" &
done
wait
rm -f "$LIST".*
