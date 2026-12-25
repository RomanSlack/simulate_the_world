"""Table of per-pass GPU ms from bench/swarm_perf.sh. Usage: swarm_perf.py OUT_DIR [BASELINE_DIR]"""
import json, os, statistics as st, sys
from pathlib import Path

GPU = os.environ.get("GPU", "RTX 4090, pod")  # label of every table
LAST = 240  # frames kept: after streaming and shadows settle

def load(d):
    out = {}
    for f in sorted(Path(d).glob("*/stats.jsonl")):
        gpu, wall = [], []
        for line in open(f):
            r = json.loads(line)
            (gpu if r["type"] == "gpu" else wall if r["type"] == "frame" else []).append(r)
        if not gpu: continue
        tail = gpu[-LAST:]
        names = {k for r in tail for k in r["passes"]}
        med = {k: st.median(r["passes"].get(k, 0.0) for r in tail) for k in names}
        q = lambda v, p: sorted(v)[int((len(v) - 1) * p)]
        t = [r["gpu_ms_total"] for r in tail]
        w = [r["wall_ms"] for r in wall]
        out[f.parent.name] = (med, q(t, .5), q(t, .99), q(w[-LAST:], .5), q(w[-LAST:], .99), max(w), w)
    return out

a = load(sys.argv[1]); b = load(sys.argv[2]) if len(sys.argv) > 2 else None
poses = list(a)
smi = Path(sys.argv[1]) / "smi.csv"
if smi.exists():
    rows = [l.split(", ") for l in smi.read_text().splitlines() if l.count(",") == 2]
    busy = [int(r[1]) for r in rows if int(r[2]) > 50]
    if busy: print(f"{GPU}, clock while busy: median {st.median(busy)} MHz, min {min(busy)}")
print(f"{GPU + ' ms p50':34}" + "".join(f"{p:>22}" for p in poses))
def row(name, get):
    c = ""
    for p in poses:
        v = get(a[p]); c += f"{v:13.3f}"
        c += f" {v - get(b[p]):+8.3f}" if b and p in b else " " * 9
    print(f"{name:34}" + c)
for i, n in ((1, "gpu total p50"), (2, "gpu total p99"), (3, "wall p50"), (4, "wall p99"), (5, "wall max (all)")):
    row(n, lambda x: x[i])
names = {k for p in poses for k in a[p][0]}
for k in sorted(names, key=lambda k: -max(a[p][0].get(k, 0) for p in poses)):
    if max(a[p][0].get(k, 0) for p in poses) >= 0.03: row(k, lambda x: x[0].get(k, 0.0))
