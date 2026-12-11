"""S17 timing summary from timing.sh outputs (run from the repo root).

Usage: python3 -I spikes/s17-orbit-to-rock/timing_summary.py [tag]
App: frame wall ms and GPU ms over the whole run and per band, CPU terrain prepare
in B4, nvidia-smi clock statistics. S10: GPU ms (max of 2 reps) over all frames and
over frames rendered at P0 and >= 2,700 MHz, per distance decade.
"""
import bisect
import datetime
import json
import math
import sys

tag = sys.argv[1] if len(sys.argv) > 1 else "s17time"


def pct(v, q):
    s = sorted(v)
    return s[min(len(s) - 1, max(0, math.ceil(q * len(s)) - 1))] if s else float("nan")


def smi(path):
    rows = []
    for line in open(path):
        p = [x.strip() for x in line.split(",")]
        try:
            t = datetime.datetime.strptime(p[0], "%Y/%m/%d %H:%M:%S.%f").timestamp() * 1e3
            rows.append((t, p[1], float(p[2].split()[0])))
        except (ValueError, IndexError):
            pass
    return rows


def clocks(rows, name):
    cl = [r[2] for r in rows]
    p0 = sum(r[1] == "P0" for r in rows) / len(rows)
    hi = sum(c >= 2700 for c in cl) / len(cl)
    print(f"{name} nvidia-smi: {len(rows)} samples, P0 {p0:.0%}, >= 2,700 MHz {hi:.0%}, median {pct(cl, 0.5):.0f} MHz")


fr = [json.loads(line) for line in open(f"out/s17/app-{tag}.jsonl")]
f = [r for r in fr if r["type"] == "frame"][1:]
g = {r["graph_frame"]: r["gpu_ms_total"] for r in fr if r["type"] == "gpu"}
w = [r["wall_ms"] for r in f]
gt = list(g.values())
print(f"app: {len(f)} frames, wall p50 {pct(w, .5):.2f} p99 {pct(w, .99):.2f} max {max(w):.1f} ms, {sum(x > 10 for x in w)} over 10 ms; GPU p50 {pct(gt, .5):.3f} p99 {pct(gt, .99):.3f} max {max(gt):.3f}")
for b in sorted({r["band"] for r in f}):
    v = [r for r in f if r["band"] == b]
    vw = [r["wall_ms"] for r in v]
    vg = [g[r["graph_frame"]] for r in v if r["graph_frame"] in g]
    pr = [r["prepare_ms"] for r in v]
    print(f"  {b}: {len(v)} frames, wall p50 {pct(vw, .5):.2f} p99 {pct(vw, .99):.2f}, GPU p50 {pct(vg, .5):.3f} p99 {pct(vg, .99):.3f}, terrain prepare p50 {pct(pr, .5):.2f} p99 {pct(pr, .99):.2f}, clusters p50 {pct([r['clusters'] for r in v], .5)}")
clocks(smi(f"out/s17/pstate-app-{tag}.csv"), "app")

ps = smi(f"out/s10/pstate-talus-{tag}.csv")
clocks(ps, "s10")
sf = [json.loads(line) for line in open(f"out/s10/frames_talus_{tag}.jsonl")]
pt = [r[0] for r in ps]
for r in sf:
    i = min(bisect.bisect_left(pt, r["wall_ms"]), len(ps) - 1)
    r["full"] = ps[i][1] == "P0" and ps[i][2] >= 2700
ok = [r for r in sf if r["full"]]
for name, v in (("all", sf), ("full clock", ok)):
    ms = [r["ms"] for r in v]
    print(f"s10 {name}: {len(v)} frames, GPU p50 {pct(ms, .5):.2f} p95 {pct(ms, .95):.2f} p99 {pct(ms, .99):.2f} max {max(ms):.2f} ms")
for lo, hi in ((1, 3), (0.1, 1), (0.01, 0.1), (0.001, 0.01)):
    ms = [r["ms"] for r in ok if lo <= r["dist"] < hi]
    print(f"  {lo} to {hi} m: {len(ms)} frames, p50 {pct(ms, .5):.2f} p99 {pct(ms, .99):.2f} max {max(ms) if ms else float('nan'):.2f}")
