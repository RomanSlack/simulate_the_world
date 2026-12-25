"""Relations the generator needs, from the fit traces: flank slope and rounding against coarse curvature,
wander of the crest line, relief along it."""
import sys

import numpy as np

H = 24
ALL = sys.argv[1] == "--all"                                                   # else fit windows only
P, Q, T = (np.concatenate([np.load(p)[k] for p in sys.argv[1 + ALL:]]) for k in "PQT")
P, Q = P[ALL | ~T], Q[ALL | ~T]
o = np.arange(-H, H + 1)
core = np.abs(o) <= 12
kq = ((2 * Q[:, :, H] - Q[:, :, H - 8] - Q[:, :, H + 8]) / 64).mean(1)          # coarse crest curvature
pm = np.argmax(np.where(core, P, -1e9), 2)
top = np.take_along_axis(P, pm[..., None], 2)[..., 0]
at = lambda q: (np.take_along_axis(P, np.clip(pm - q, 0, 48)[..., None], 2) + np.take_along_axis(P, np.clip(pm + q, 0, 48)[..., None], 2))[..., 0] / 2
dr = {q: (top - at(q)).mean(1) for q in (1, 2, 4, 8, 12)}
S = (dr[12] - dr[8]) / 4
w = pm - H
res = P[:, :, H] - Q[:, :, H]
mid = (P - Q).mean(1)
print("k32 bin | n | S flank | S/k m | drops 1 2 4 8 12 | wander rms m | wander detrended | octaves of wander 1..32 | top-coarse top | octaves of top-coarse top")
for lo, hi in ((.3, .5), (.5, .7), (.7, .9), (.9, 1.2), (1.2, 1.6), (1.6, 3)):
    m = (kq * 32 >= lo) & (kq * 32 < hi)
    if m.sum() < 6:
        continue

    def octs(a):
        a, r = a.astype(float), []
        for _ in range(6):
            b = (a[:, ::2] + a[:, 1::2]) / 2
            r.append(np.sqrt(((a - b.repeat(2, 1)) ** 2).mean()))
            a = b
        return " ".join(f"{v:.2f}" for v in r)
    ct = Q[m][:, :, core].max(2)
    print(f"{lo}-{hi} | {m.sum()} | {np.median(S[m]):.2f} | {np.median(S[m] / kq[m]):.1f} |", " ".join(f"{np.mean(dr[q][m]):.2f}" for q in dr),
          f"| {np.sqrt((w[m] ** 2).mean()):.1f} | {(w[m] - w[m].mean(1, keepdims=True)).std():.1f} | {octs(w[m])} | {(top[m] - ct).mean():+.2f} | {octs(top[m] - ct)}")
    # straight line: residual at fixed offsets from the coarse crest
    print("     mean lidar - coarse at offset -24..24 step 4:", " ".join(f"{v:+.2f}" for v in mid[m].mean(0)[::4]))
