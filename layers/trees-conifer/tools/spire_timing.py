#!/usr/bin/env python3
"""p50 / p99 of the stand pass from spire_timing.sh output (frames 20 on); prints the GPU clock."""
import json
import sys

import numpy as np

for d in sys.argv[1:]:
    ms = []
    for line in open(f"{d}/stats.jsonl"):
        if not line.startswith("{"):
            continue
        r = json.loads(line)
        if r.get("type") == "gpu" and r.get("graph_frame", 0) >= 20:
            p = r["passes"]
            v = p.get("trees_conifer_stand") if isinstance(p, dict) else next((x[1] for x in p if x[0] == "trees_conifer_stand"), None)
            if v is not None:
                ms.append(v)
    clk = [float(l.split(",")[1].split()[0]) for l in open(f"{d}/clocks.csv") if l.count(",") >= 2]
    ms = np.array(ms)
    print(f"{d}: stand p50 {np.percentile(ms, 50):.3f} p99 {np.percentile(ms, 99):.3f} ms (n {len(ms)}), clock median {np.median(clk):.0f} MHz")
