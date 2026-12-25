#!/bin/bash
# Longest frames across date borders on the live path (ADR 0200), with an already built stw.
#   tools/remote layers/time-slider/tools/season_border.sh hour|snow OUTDIR
# hour: a cloud hour (swapped in place), then a month step into the July albedo (a new engine).
# snow: a snow day in the next month (swapped), then a date without a snow field (old data kept).
set -uo pipefail
WHAT=$1; OUT=$2; mkdir -p "$OUT"
case $WHAT in
hour) DATE="--utc 2012-06-25T17:50"; KEYS='10.0 key T down\n10.1 key T up\n20.0 key Shift down\n20.1 key Period down\n20.2 key Period up\n20.3 key Shift up\n45 quit\n' ;;
snow) DATE="--utc 2013-01-31T15:00 --snow"; KEYS='10.0 key Period down\n10.1 key Period up\n20.0 key Shift down\n20.1 key Period down\n20.2 key Period up\n20.3 key Shift up\n30 quit\n' ;;
esac
printf "$KEYS" > "$OUT/$WHAT.script"
tools/gpu-lock --shared timeout -k 10 120 "$CARGO_TARGET_DIR/release/stw" --headless --size 1280x720 --no-hud \
  --stand 40.701214,-111.858794,156,2 --clouds --trees --grass --shrubs --rock --forest --materials analytic $DATE \
  --input-script "$OUT/$WHAT.script" --stats "$OUT/$WHAT.jsonl" 2>&1 |
  python3 -uc 'import sys,time
t=time.time()
for l in sys.stdin: print(f"{time.time()-t:8.3f} {l}",end="")' > "$OUT/$WHAT.log"
grep -E "season data|panick|FAILED|error" "$OUT/$WHAT.log" | cut -c1-220
python3 - "$OUT/$WHAT.jsonl" <<'E2'
import json, sys
fr = [r for r in map(json.loads, open(sys.argv[1])) if r["type"] == "frame"]
t = 0.0
for i, r in enumerate(fr):
    t += r["wall_ms"] / 1e3
    if i > 60 and r["wall_ms"] > 60:
        print(f"frame {i:5d} at {t:6.2f} s: {r['wall_ms']:7.1f} ms (engine {r['engine_cpu_ms']:.1f}, waiting for a core {r['sched_wait_ms'] or 0:.1f})")
w = sorted(r["wall_ms"] for r in fr[60:])
print(f"{len(w)} frames after the first 60: p50 {w[len(w) // 2]:.1f}  p99 {w[len(w) * 99 // 100]:.1f}  max {w[-1]:.1f} ms")
E2
