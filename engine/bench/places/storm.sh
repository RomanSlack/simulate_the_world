#!/bin/bash
# May thunderstorm at the home view: before, during, after. Needs --weather storm (ADR 0110).
#   tools/remote bench/places/storm.sh OUT_DIR [name,name|all] [extra stw flags]
# The storm runs on local mean solar time (UTC = hour + 7.457 here): cloud builds from noon,
# rain 14:20 to 17:10, clear by 19:00. 24 May: sunset at about 19:15 solar (02:42 UTC).
# One process per view, two at a time, shared GPU lock, no timing claims. W= adds overrides
# to the storm (",wet=0"). BIN= picks a binary. Raw frames and logs stay in /root/place-storm-raw.
set -uo pipefail
OUT=$(realpath -m "$1"); WANT=${2:-all}; shift; shift || true; RAW=/root/place-storm-raw/$(date +%d-%H%M%S); mkdir -p "$OUT" "$RAW"
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
P=40.701214,-111.858794
one() { # name, pose flags...
  local n=$1; shift; [[ $WANT == all || ,$WANT, == *,$n,* ]] || return 0
  while [ "$(jobs -rp | wc -l)" -ge 2 ]; do wait -n; done
  { local r="$RAW/$n"; mkdir -p "$r"
    tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots "${SHOTS:-0}" --shots-dir "$r" --warm "${WARM:-120}" $FULL "$@" > "$r/log.txt" 2>&1 < /dev/null \
      && python3 -c "
from PIL import Image; import glob
fs=sorted(glob.glob('$r/*.ppm'))
for f in fs: Image.open(f).save('$OUT/$n'+('' if len(fs)==1 else '-'+f[-9:-4])+'.jpg', quality=92)" \
      && echo "ok $n" || { echo "FAIL $n"; tail -3 "$r/log.txt" | cut -c1-300; }
    } &
}
S="--weather storm${W:-}"
X=("$@")
home() { one "home-$1" --stand $P,156,2 --utc "$2" $S "${X[@]}"; }
home 1300 2012-05-24T20:27        # before: towers build over the range
home 1400 2012-05-24T21:27
home 1530 2012-05-24T22:57        # during
home 1630 2012-05-24T23:57
home 1740 2012-05-25T01:07        # after
home 1830 2012-05-25T01:57
one home-dry --stand $P,156,2 --utc 2012-05-24T22:57 --weather off "${X[@]}"
one ground-1530 --stand $P,156,-35 --utc 2012-05-24T22:57 $S "${X[@]}"
one ground-1740 --stand $P,156,-35 --utc 2012-05-25T01:07 $S "${X[@]}"
one ground-dry --stand $P,156,-35 --utc 2012-05-24T22:57 --weather off "${X[@]}"
one west-1530 --stand $P,280,3 --utc 2012-05-24T22:57 $S "${X[@]}"      # bright gap under the base
one east-1830 --stand $P,100,8 --fov 70 --utc 2012-05-25T01:57 $S "${X[@]}"  # antisolar side
one wide-1530 --stand 40.6560,-111.7900,300,-5 --eye 600 --fov 60 --utc 2012-05-24T22:57 $S "${X[@]}"
wait
# The whole storm as one clip (400 frames, 13:00 to 19:00 solar), for jumps between stages:
#   lapse NAME START END: writes OUT/NAME.mp4 and per frame statistics to NAME.jsonl.
lapse() {
  [[ ,$WANT, == *,$1,* ]] || return 0
  tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --stand $P,156,2 --size 960x540 --utc "$2" --time-lapse "$3,4" --step 1 --once \
    --record "$OUT/$1.mp4" --record-width 960 --record-fps 100 --stats "$OUT/$1.jsonl" $FULL $S "${X[@]}" > "$RAW/$1.txt" 2>&1 < /dev/null \
    && echo "ok $1" || { echo "FAIL $1"; tail -3 "$RAW/$1.txt" | cut -c1-300; }
}
lapse lapse-all 2012-05-24T20:27 2012-05-25T02:27
lapse lapse-onset 2012-05-24T21:24 2012-05-24T22:24
# Check that a dry June noon at the same place does not change.
one noon-ground --stand $P,156,-35 --utc 2012-06-25T21:00 "${X[@]}"
wait
# One rain cell reaching the viewer: 8 minutes in 1.2 s steps.
lapse lapse-cell 2012-05-24T23:03 2012-05-24T23:11
