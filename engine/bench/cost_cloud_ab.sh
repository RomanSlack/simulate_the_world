#!/bin/bash
# A/B of the cloud shadow, sky-light and froxel savings (cost-cloud-shadow): old and new passes from
# one binary (STW_COST_OLD), per-pass GPU times and a still at a fixed exposure for each view.
# OUT_DIR outside the worktree (raw stills are not synced back). Pod only: STW_REMOTE_WT=/root/wt tools/remote bench/cost_cloud_ab.sh OUT_DIR [view ...]
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
BIN=$CARGO_TARGET_DIR/release/stw
. bench/swarm_pose.sh
view() {
  case $1 in
    lowsun) echo "--stand $P,120,4 --utc 2012-06-26T01:45";;
    twilight) echo "--stand $P,300,6 --utc 2012-06-26T03:35";;
    *) pose "$1";;
  esac
}
expo() { case $1 in twilight) echo 2.8,0.05,400;; lowsun) echo 8,0.005,100;; *) echo 8,0.0025,100;; esac; }
run() { # view, label, old passes
  local d=$OUT/$1/$2; mkdir -p "$d"
  env STW_COST_OLD="$3" tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --size 1920x1080 --shots 0 --shots-dir "$d" \
    --warm "${WARM:-700}" --per-pass --stats "$d/stats.jsonl" $(view "$1") --exif "$(expo "$1")" $FULL ${EXTRA:-} > "$d/log.txt" 2>&1 || { echo "FAIL $1 $2: $(tail -2 "$d/log.txt" | tr '\n' ' ' | cut -c1-300)"; return; }
  python3 -c "from PIL import Image; Image.open('$d/shot-00000.ppm').save('$d.png')" && echo "ok $1 $2"
}
for v in "${@:-vv014}"; do
  run "$v" new ""; run "$v" old sky,shadow,froxel; run "$v" old2 sky,shadow,froxel
  python3 bench/cost_cloud_ab.py "$OUT" "$v"
done

