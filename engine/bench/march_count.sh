#!/bin/bash
# Count mode of the plant marches (fast-far-march): which pixels the conifer stand, shrubs.surface
# and the steppe march, how many cells they look at, how much of it is not shown. On the pod:
#   tools/remote bench/march_count.sh OUT_DIR [pose ...]     (raw dumps, about 100 MB a pose: OUT_DIR outside the worktree)
set -uo pipefail
OUT=$(realpath -m "$1"); shift
. "$(dirname "$0")/swarm_pose.sh"
for n in "${@:-owner}"; do
  mkdir -p "$OUT/$n"
  STW_DUMP_LIGHT=1 STW_STAND_DEBUG=40 STW_SHRUBS_DEBUG=40 STW_MAT_DEBUG=4 tools/gpu-lock --shared timeout 200 "${BIN:-$CARGO_TARGET_DIR/release/stw}" \
    --headless --no-hud --size 1920x1080 --shots 0 --shots-dir "$OUT/$n" --warm "${WARM:-120}" $(pose "$n") $FULL > "$OUT/$n/log.txt" 2>&1 \
    && python3 bench/march_count.py "$OUT/$n/shot-00000" || { echo "FAIL $n"; tail -3 "$OUT/$n/log.txt"; }
done
