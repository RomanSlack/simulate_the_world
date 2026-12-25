"""Longest frames of a live replay (bench: a month step under apps/stw/scripts/season-step.txt).
Usage: season_stall.py STATS.jsonl [SKIP_FRAMES]. Prints the frames over 50 ms and wall percentiles."""
import json, sys
skip = int(sys.argv[2]) if len(sys.argv) > 2 else 60
fr = [r for r in map(json.loads, open(sys.argv[1])) if r["type"] == "frame"][skip:]
w = [r["wall_ms"] for r in fr]
s = sorted(w)
t = 0.0
for i, r in enumerate(fr):
    t += r["wall_ms"]
    if r["wall_ms"] > 50:
        print(f"frame {i + skip:5d} at {t / 1e3:6.1f} s: {r['wall_ms']:8.1f} ms  (not scheduled {r.get('sched_wait_ms', 0):.1f} ms)")
q = lambda p: s[int((len(s) - 1) * p)]
print(f"{len(w)} frames after the first {skip}: wall p50 {q(.5):.1f}  p99 {q(.99):.1f}  max {s[-1]:.1f} ms")
