"""Ladder table: analyze.py cmp for every (observer, sun, distance) where both images exist.

    python table.py <eng_prefix> <out.jsonl>

Prints one row per image pair with the ADR 0010 quantities (mean luminance error, colour dE,
coverage C, sunlit ground J, 16x16 block-mean error and contrast ratio).
"""
import json
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from analyze import path  # noqa: E402

P, OUT = sys.argv[1], sys.argv[2]
if os.path.exists(OUT):
    os.remove(OUT)
here = os.path.dirname(os.path.abspath(__file__))
print(f"{'obs':4} {'sun':6} {'dist':>6} {'mean_rel':>9} {'dE':>6} {'C ref':>6} {'C eng':>6} {'J ref':>6} {'J eng':>6} {'b16 mad':>8} {'b16 contr':>9}")
for obs in ["cam", "eye"]:
    for sun in ["side60", "low20", "hot40"]:
        for d in ["16000", "4000", "1000", "200", "30", "3", "0.3"]:
            r, e = f"ref-{obs}-{sun}-{d}", f"{P}-{obs}-{sun}-{d}"
            if not (os.path.exists(path(r)) and os.path.exists(path(e))):
                continue
            out = subprocess.run([sys.executable, os.path.join(here, "analyze.py"), "cmp", r, e, "--log", OUT], capture_output=True, text=True, cwd=here)
            m = json.loads(out.stdout)
            print(f"{obs:4} {sun:6} {d:>6} {m['mean_rel']:+9.3f} {m['dE_mean_color']:6.2f} {m['C_ref']:6.3f} {m['C_eng']:6.3f} {m['J_ref']:6.3f} {m['J_eng']:6.3f} {m['block16_mad']:8.2f} {m['block16_contrast_ratio']:9.2f}")
