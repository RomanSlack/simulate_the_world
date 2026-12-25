"""One-sided relief terms (cover_edges_bins.py showed that only steeper, higher and drier ground differs).
Weights of landforms/edges.rs. Fit on the west half of Olympus, judged on its east half and on Red Butte.
  python cover_edges_fit2.py DIR_WITH_PACKS [edges.rs]   (with edges.rs: judge the weights in it)
"""
import sys
import cover_edges_fit as F
from cover_edges_fit import *
FT2 = ["steeper", "crest 3 m", "crest 10 m", "drier"]

def terms(X, K):  # the same as terms() in edges.rs
    m = lambda a: a - (a * K).sum(1)[:, None] / K.sum(1)[:, None]
    return np.stack([np.clip(m(X[..., 0]) - 0.05, 0, 0.30) / 0.10, np.clip(-X[..., 1] - 0.10, 0, 0.60) / 0.30,
                     np.clip(-X[..., 2] - 0.30, 0, 1.70) / 0.80, np.clip(-m(X[..., 3]), 0, 3) / 1.5], -1)

if __name__ == "__main__":
    sys.stdout.reconfigure(line_buffering=True); os.chdir(sys.argv[1]); one = np.ones(4); al = [0, 1, 2, 3]
    x, y, ok = load("pack_olympus.npz"); h = y.shape[1] // 2
    D = {"olympus west": blocks(x[:, :h], y[:, :h], ok[:, :h], 260), "olympus east": blocks(x[:, h:], y[:, h:], ok[:, h:], 260)}
    D["red butte"] = blocks(*load("pack_redbutte.npz"), 260)
    D = {k: (terms(X, K), Y, K) for k, (X, Y, K) in D.items()}
    def show(w, t):
        print(t, FT2)
        for k in range(5): print("    %-11s" % CL[k], w[k].round(3))
    if len(sys.argv) > 2:  # judge the weights in edges.rs instead of fitting
        import re
        t = re.search(r"const W:.*?= \[(.*?)\];", open(sys.argv[2]).read(), re.S)[1]
        w = np.array([[float(v) for v in r.split(",")] for r in re.findall(r"\[([^\[\]]*)\]", t)]); w = np.c_[w, np.zeros(5)]; show(w, "shipped")
    W = {}
    for tr in D if len(sys.argv) < 3 else []:
        W[tr] = fit(*D[tr], one, al, 7); show(W[tr], "fit on " + tr)
        for te in D: judge(*D[te], one, al, W[tr], te)
    w = W["olympus west"] if W else w
    for te in D:  # does the fitted model give the measured shift?
        X, Y, K = D[te]; p, s, I = judge(X, Y, K, one, al, w, te)
        for f in range(4):
            for a, z in ((-1, 1e-6), (1e-6, .5), (.5, 1.5), (1.5, 9)):
                q = (X[..., f] > a) & (X[..., f] <= z) & K
                if q.sum() > 300: print("  %-14s %-10s %4.1f..%-3.1f n %6d bare: measured %+.3f model %+.3f | brush %+.3f %+.3f" % (te, FT2[f], a, z, q.sum(), (I - s[:, None])[q][:, :2].sum(1).mean(), (p - s[:, None])[q][:, :2].sum(1).mean(), (I - s[:, None])[q][:, 4].mean(), (p - s[:, None])[q][:, 4].mean()))
