"""What does real ground score against real ground? Every window's lidar judged by the lidar of the other windows of
its zone, with the factor of score.py.   python control.py score_dir START"""
import json
import sys
from itertools import permutations

import numpy as np

rows = json.load(open(f"{sys.argv[1]}/score{sys.argv[2]}.json"))
f = lambda a, b: float(np.abs(np.log(np.array(a["lidar"]["spectra"]) / np.array(b["lidar"]["spectra"]))).mean())
all_ = []
for z in ("front", "foothills", "high"):
    v = [f(a, b) for a, b in permutations([r for r in rows if r["zone"] == z], 2)]
    all_ += v
    print(f"control, lidar of another {z} window: {np.exp(np.mean(v)):.2f}")
print(f"control, all zones: {np.exp(np.mean(all_)):.2f}")
