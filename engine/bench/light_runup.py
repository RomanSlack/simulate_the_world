#!/usr/bin/env python3
"""lighting-gi-0016: how unfinished terrain shadows are for a moving camera. Compares light.sun_vis on arrival
(STW_RUN_UP, first held frame) and later with the settled frame. usage: light_runup.py DIR [W H]"""
import sys, glob, re, os
import numpy as np
W, H = (int(x) for x in sys.argv[2:4]) if len(sys.argv) > 3 else (1920, 1080)
for d in sorted(glob.glob(sys.argv[1] + "/*/")):
    by = {}
    for p in glob.glob(d + "*.sunvis.w*.f16"):
        m = re.search(r"shot-(\d+)\.sunvis\.w(\d+)", p); by.setdefault(m[1], {})[int(m[2])] = p
    for shot, fr in sorted(by.items()):
        load = lambda n: np.clip(np.fromfile(fr[n], "<f2").reshape(H, W).astype("f4"), 0, 1)
        k = sorted(fr); ref = load(k[-1]); land = np.isfinite(ref)
        row = []
        for n in k:
            e = load(n) - ref; e = e[land]
            row.append("w%d %.2f%% (missing %.2f)" % (n, 100 * (abs(e) > .5).mean(), 100 * (e > .5).mean()))
        print(os.path.basename(d[:-1]), shot, "shaded %.3f |" % (ref < .5).mean(), " ".join(row[:1] + row[1:-1][::3] + row[-2:-1]))
