#!/bin/bash
# GPU memory per view, one stw process at a time: the engine's own table by layer (settled, and
# the start-up peak) and what the driver counts for that process alone. Not a timing run.
#   STW_REMOTE_WT=/root/wt tools/remote bench/vram.sh NEW_OUT_DIR [view ...]
# Views: bench/swarm_pose.sh (default: the ten of the review set, at their review sizes).
# Needs a built stw. `pgrep -P`: stw is the child of timeout. Deletes nothing; give a folder outside the worktree, images stay there as PPM.
set -uo pipefail
OUT=$1; shift
. bench/swarm_pose.sh
[ $# -gt 0 ] || set -- $REVIEW
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
export STW_GPU_MEM=80 STW_GPU_MEM_PEAK=12
for v in "$@"; do
  d=$OUT/$v; mkdir -p "$d"
  case $v in
    vv*) flags="--trees --forest --rock --shrubs --materials analytic $(python3 -c "
import json; print('--size %dx%d' % tuple(json.load(open('bench/mountains/views.json'))['$v']['size']))")";;
    *) flags="$FULL";;
  esac
  # shellcheck disable=SC2046,SC2086,SC2016
  tools/gpu-lock --shared bash -c 'd=$1; shift
    "$@" > "$d/log.txt" 2>&1 & p=$!
    while [ -d /proc/$p ] && ! grep -q "^State:.Z" /proc/$p/status; do
      nvidia-smi --query-compute-apps=pid,used_memory --format=csv,noheader,nounits | awk -F", " -v p="$(pgrep -P $p)" "\$1 == p { print \$2 }"
      python3 -c "import time; time.sleep(0.2)"
    done > "$d/driver.txt"
    wait $p; echo $? > "$d/exit.txt"' _ "$d" timeout -s KILL 280 "$BIN" --headless --no-hud --shots 0 --shots-dir "$d" --warm "${WARM:-120}" $(pose "$v") $flags
done
python3 - "$OUT" "$@" <<'PY'
import re, sys
out = sys.argv[1]
print(f"{'view':14} {'exit':>4} {'allocated':>9} {'reserved':>9} {'peak res.':>9} {'driver end':>10} {'driver peak':>11}  MB")
for v in sys.argv[2:]:
    t = open(f"{out}/{v}/log.txt").read()
    r = [(int(a), int(b)) for a, b in re.findall(r"GPU memory: (\d+) MB allocated, (\d+) MB reserved", t)]
    d = [int(x) for x in open(f"{out}/{v}/driver.txt").read().split()] or [0]
    e = open(f"{out}/{v}/exit.txt").read().strip()
    settled = "summary" in t and bool(r)
    print(f"{v:14} {e:>4} {r[-1][0] if settled else -1:9} {r[-1][1] if settled else -1:9} {max([b for _, b in r] or [-1]):9} {d[-1]:10} {max(d):11}", "wgpu error" if "wgpu error" in t else "")
PY
