"""Scarp numbers from the lines scan.py writes.   python fit.py PROF.jsonl ... > scarps.jsonl

Fit per profile: far slope b below and above (common), offset H, middle x0, half width w of
z = c + b x - H/2 erf((x - x0) / w), x positive to the down-dropped side. Max slope of the scarp alone is H / (w sqrt(pi)).
A profile counts as a scarp when H >= 1 m, the step explains at least 60% of what the tilted line leaves, and w < 25 m.
"""
import json
import sys

import numpy as np
from scipy.special import erf

x = np.arange(-60, 61.0)
X0, W = np.arange(-20, 20.1, 2), np.array([1.5, 2, 3, 4, 5, 6, 8, 10, 12, 15, 18, 22, 27])
M = [(a, w) for a in X0 for w in W]
Q = np.stack([np.linalg.qr(np.c_[np.ones(121), x, -erf((x - a) / w) / 2])[0] for a, w in M])
line = np.c_[np.ones(121), x]
Lp = np.linalg.pinv(line)
for f in sys.argv[1:]:
    for d in map(json.loads, open(f)):
        z = np.array(d.pop("z"))
        r0 = np.sum((z - line @ (Lp @ z)) ** 2)
        a, w = M[int(np.argmax(np.sum((z - z.mean()) @ Q * ((z - z.mean()) @ Q), 1)))]
        p = np.linalg.lstsq(np.c_[np.ones(121), x, -erf((x - a) / w) / 2], z, rcond=None)[0]
        r = np.sum((z - p[0] - p[1] * x + p[2] * erf((x - a) / w) / 2) ** 2)
        s = np.gradient(z)
        k = np.abs(x - a) < 2 * w + 2
        d.update(H=round(float(p[2]), 2), w=float(w), x0=float(a), b=round(float(-p[1]), 3), gain=round(1 - r / r0, 3) if r0 > 0 else 0,
                 rms=round(float(np.sqrt(r / 121)), 2), smax=round(float(-s[k].min()), 3), elev=round(float(z.mean())),
                 dip_m=round(float((z - p[0] - p[1] * x + p[2] * erf((x - a) / w) / 2)[(x > a + w) & (x < a + w + 25)].min(initial=0)), 2))
        d["ok"] = bool(p[2] >= 1 and d["gain"] >= .6 and w < 25)
        print(json.dumps(d))
