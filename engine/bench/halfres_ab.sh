#!/bin/bash
# lane fast-halfres: STW_LOCAL_HALF=0, 0 again (noise) and 1, one binary, same pose and frame count, with per-pass times (shared GPU: indicative).
# bench/halfres_ab.sh OUT pose...
# Compare e_sky in the three logs first: runs of one build end in one of two light states. FIX: flags for every run, e.g. a fixed exposure; NO_CLOUDS=1 leaves the clouds out (their light differs from run to run).
set -u; OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"; . "$(dirname "$0")/swarm_pose.sh"
[ -z "${NO_CLOUDS:-}" ] || FULL=${FULL#--clouds }
for n in "$@"; do
  case $n in mid) a="--stand $P,250,-8 --utc 2012-06-25T17:00";; low) a="--stand $P,120,4 --utc 2012-06-26T01:45";; *) a=$(pose "$n");; esac
  for v in full:0 again:0 half:1; do d=$OUT/$n-${v%:*}; mkdir -p "$d"
    tools/gpu-lock --shared timeout 400 env STW_LOCAL_LIGHT=1 STW_LOCAL_HALF=${v#*:} "$CARGO_TARGET_DIR/release/stw" --headless --no-hud --size 1920x1080 --shots 0 --shots-dir "$d" --warm "${WARM:-120}" --per-pass --stats "$d/stats.jsonl" $FULL $a ${FIX:-} > "$d/log.txt" 2>&1 || { echo "FAIL $n $v"; tail -3 "$d/log.txt" | cut -c1-300; }
  done
  python3 bench/halfres_ab.py "$OUT" "$n"
done
