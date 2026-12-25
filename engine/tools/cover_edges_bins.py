"""Cover against relief inside 32 m blocks, by bins: departure from the block's own shares.
  python cover_edges_bins.py DIR_WITH_PACKS
"""
import sys
from cover_edges_fit import *
os.chdir(sys.argv[1])
for w in ("olympus", "redbutte"):
    X, Y, K = blocks(*load(f"pack_{w}.npz"), 2300)
    I = np.eye(5, dtype="f4")[Y] * K[..., None]; s = I.sum(1) / K.sum(1)[:, None]; bare = s[:, 0] + s[:, 1]
    sl = X[..., 0]; sd = sl.std(1); med = np.median(sl, 1)
    sets = {"all": sd > 0, "even slope (sd of sin under .07)": sd < .07, "ledgy (sd over .12)": sd > .12, "ledgy, bare .15 to .85": (sd > .12) & (bare > .15) & (bare < .85), "even, bare .15 to .85": (sd < .08) & (bare > .15) & (bare < .85)}
    for n, b in sets.items():
        if b.sum() < 15: print(w, n, "only", b.sum()); continue
        k = K[b]; D = (I[b] - s[b][:, None]); print("==", w, n, int(b.sum()), "blocks, shares", s[b].mean(0).round(2), "median slope deg", np.degrees(np.arcsin(np.median(med[b]))).round(0), "|", CL)
        c = k.sum(1)[:, None]; m = lambda a: a - (a * k).sum(1)[:, None] / c
        F = {"slope departure (sin)": (m(X[b][..., 0]), (-.3, -.2, -.1, -.03, .03, .1, .2, .3)), "absolute slope (deg)": (np.degrees(np.arcsin(X[b][..., 0])), (15, 25, 35, 45, 55, 65)),
             "hollow 3 m": (X[b][..., 1], (-.5, -.2, -.07, -.02, .02, .07, .2, .5)), "hollow 10 m": (X[b][..., 2], (-1.5, -.6, -.2, -.05, .05, .2, .6, 1.5)), "log2 area departure": (m(X[b][..., 3]), (-2, -1, 0, 1, 2, 4, 6))}
        for f, (v, e) in F.items():
            e = (-99,) + e + (99,)
            for a, z in zip(e, e[1:]):
                q = (v >= a) & (v < z) & k
                if q.sum() > 800: print("  %-22s %6s..%-5s %.3f " % (f, a, z, q.sum() / k.sum()), D[q].mean(0).round(3), "bare %+.3f of %.2f" % (D[q][:, :2].sum(1).mean(), s[b][np.nonzero(q)[0]][:, :2].sum(1).mean()))
