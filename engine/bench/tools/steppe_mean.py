"""What a field of drawn steppe plants (steppe_plants.slang, ADR 0168) looks like from far away:
places plants, makes their elements with the shader's formulas, splats them orthographically and
prints for each part the share of the view and its light, S per unit of sun and K per unit of sky.
Then fits S = a phase + b sin(sun) + c, K = k for `under_plants` in steppe.slang. Runs on the pod."""
import numpy as np
R = np.random.default_rng(7)
PS, PT = 0.16, 5.1 * 0.8   # plants per m2 (shares 0.30 and 0.48 of the cells)
W, D = 5.0, 46.0
sm = lambda a, b, x: (lambda t: t * t * (3 - 2 * t))(np.clip((x - a) / (b - a), 0, 1))
nz = lambda v: v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-9)

def field(sun, eye):
    up = np.array([0, 0, 1.0]); out = []
    n = R.poisson(PS * W * D); N = 400
    tall = np.clip(0.8 * R.random(n) + 0.10, 0, 1); hm = 0.30 + 0.70 * tall ** 2
    rad = np.minimum(hm * (0.40 + 0.38 * R.random(n)), 0.85)
    foot = np.c_[R.random(n) * W, R.random(n) * D, np.zeros(n)]
    tone, wide = R.random(n), R.random(n)
    f = lambda a: np.repeat(a, N, 0)
    H, Rd, T, V = f(hm), f(rad), f(tone), f(wide); m = n * N
    h1, h2, h3 = R.random((m, 3)), R.random((m, 3)), R.random((m, 3))
    k = np.where(h3[:, 2] < 0.28, 0, 1 + np.floor((h3[:, 2] - 0.28) / 0.72 * 5))
    v = (V * 7.31 + k * 0.618) % 1; an = T * 2 * np.pi + 1.2566 * k + 0.5 * v
    br = Rd * np.where(k == 0, 0.60, 0.34 + 0.16 * v); top = H * np.where(k == 0, 1, 0.55 + 0.41 * ((v * 5.17) % 1)); bv = 0.6 * top
    heart = np.c_[np.cos(an) * (Rd - br) * (k > 0), np.sin(an) * (Rd - br) * (k > 0), top - bv]
    z = -0.45 + 1.45 * h1[:, 0]; r = np.sqrt(1 - z * z); u = np.c_[r * np.cos(6.2832 * h1[:, 1]), r * np.sin(6.2832 * h1[:, 1]), z]
    size = np.sqrt(2.6 * np.pi * Rd * H * 0.8 / N * 2); L, wd = size * 1.65, size * 0.62
    ax = nz(u * [0.55, 0.55, 0.35] + [0, 0, 0.62] + (h3 - 0.5) * 0.95)
    at = heart + u * np.c_[br, br, bv] * (0.6 + 0.4 * np.sqrt(h2[:, :1]))
    ac = nz(np.cross(ax, nz(eye + (h2 - 0.5) * 0.9)))
    nr = nz(u / np.c_[np.ones(m), np.ones(m), bv / br] + [0, 0, 0.4] + (h2[:, [1, 2, 0]] - 0.5) * 0.9)
    c = [at - ax * (0.75 * L)[:, None], at + ax * (0.25 * L)[:, None] + ac * (0.5 * wd)[:, None], at + ax * ((0.25 - 0.45 * h2[:, 2]) * L)[:, None] - ac * (0.5 * wd)[:, None]]
    for i, p in enumerate(c):
        rr = np.c_[1.02 * Rd, 1.02 * Rd, 0.66 * H]; a = (p - np.c_[0 * H, 0 * H, 0.38 * H]) / rr; d = sun / rr
        A, B, C = (d * d).sum(1), (a * d).sum(1), np.minimum((a * a).sum(1) - 1, 0)
        clear = np.exp(-1.9 * (-B + np.sqrt(np.maximum(B * B - A * C, 0))) / A / H)
        fl = 0.6 * R.random(m) + 0.4 * h3[:, 0]; lit = clear + 0.6 * (sm(-0.2, 0.2, clear - 0.1 - 0.75 * fl) - clear)
        deep = 0.55 if i == 0 else 1.0; ins = np.clip((a * a).sum(1), 0, 1); nl = nr @ sun; g = 1.3 * (0.8 + 0.4 * h2[:, 1])
        S = g * (lit * deep * (np.maximum(nl, 0) + 0.1 * np.maximum(-nl, 0)) + 0.03)
        K = g * (0.4 + 0.6 * ins) * (0.35 + 0.65 * sm(0, 0.7, np.clip(p[:, 2] / H, 0, 1))) * deep * (0.7 + 0.3 * nr[:, 2])
        c[i] = (f(foot) + p, S, K)
    out.append((c, 1))
    n = R.poisson(PT * W * D); N = 24
    hm = 0.62 * (0.24 + 0.38 * R.random(n)); rad = np.minimum(hm / 0.62 * (0.30 + 0.22 * R.random(n)), 0.24) * 0.85
    foot = np.c_[R.random(n) * W, R.random(n) * D, np.zeros(n)]
    H, Rd = f2(hm, N), f2(rad, N); m = n * N; h1, h2, h3 = R.random((m, 3)), R.random((m, 3)), R.random((m, 3))
    az = 6.2832 * h1[:, 0]; o = np.c_[np.cos(az), np.sin(az), 0 * az]; hb = H * (0.55 + 0.53 * h1[:, 1])
    wd = np.minimum(1.7 * 1.15 * Rd * H / N * 2 / hb, 0.8 * Rd)
    root = o * (0.3 * Rd * h1[:, 2])[:, None]; tip = o * (Rd * (0.25 + 0.8 * h2[:, 0]))[:, None] + np.c_[0 * hb, 0 * hb, hb]
    ac = nz(np.cross(tip - root, eye)) * (0.5 * wd)[:, None]; hd = (h2[:, 1] < 0.38)[:, None]
    c = [np.where(hd, root, root + ac), np.where(hd, tip + ac, root - ac), np.where(hd, tip - ac - np.c_[0 * hb, 0 * hb, 0.22 * hb * h2[:, 2]], tip)]
    nr = nz(o * 0.55 + [0, 0, 0.85]); nl = nr @ sun; g = 0.98 * (0.82 + 0.36 * h3[:, 1])
    for i, p in enumerate(c):
        ri = np.clip(p[:, 2] / H, 0, 1); S = g * ((0.42 + 0.58 * ri) * (0.75 + 0.5 * h3[:, 0]) * (np.maximum(nl, 0) + 0.3 * np.maximum(-nl, 0)) + 0.03)
        c[i] = (f2(foot, N) + p, S, g * (0.4 + 0.6 * ri) * (0.7 + 0.3 * nr[:, 2]))
    out.append((c, 2))
    return out

f2 = lambda a, N: np.repeat(a, N, 0)

def view(sun, g, res=0.02):
    e = np.array([0, -np.cos(g), np.sin(g)]); y = np.array([0, np.sin(g), np.cos(g)])
    ys = D * np.sin(g); lo, hi = 1.1 * np.cos(g), ys  # screen rows whose rays cross the whole canopy
    if hi - lo < 0.2: lo, hi = 0.75 * hi, hi
    nx, ny = int(W / res), int((hi - lo) / res); Z = np.full(nx * ny, -1e9); I = np.zeros((nx * ny, 3))
    for c, kind in field(sun, e):
        for q in range(12):
            a, b = R.random((2, len(c[0][0]))); s = a + b > 1; a, b = np.where(s, 1 - a, a), np.where(s, 1 - b, b); w = [1 - a - b, a, b]
            P = sum(wi[:, None] * ci[0] for wi, ci in zip(w, c)); S = sum(wi * ci[1] for wi, ci in zip(w, c)); K = sum(wi * ci[2] for wi, ci in zip(w, c))
            X, Y = (P[:, 0] % W / res).astype(int) % nx, ((P @ y - lo) / res).astype(int); ok = (Y >= 0) & (Y < ny) & (P[:, 2] > 0) & (P @ y > lo)
            i, d = (Y * nx + X)[ok], (P @ e)[ok]; o = np.argsort(d); i, d, S, K = i[o], d[o], S[ok][o], K[ok][o]
            j = d > Z[i]; i, d, S, K = i[j], d[j], S[j], K[j]; Z[i] = d; I[i] = np.c_[np.full(len(i), kind), S, K]
    return I, e

rows = []
for g in (1.5, 4, 12, 40, 85):
    for el in (25, 45, 65):
        for az in (0, 90, 180):
            r = np.radians; s = np.array([np.sin(r(az)) * np.cos(r(el)), -np.cos(r(az)) * np.cos(r(el)), np.sin(r(el))])
            I, e = view(s, r(g)); ca = e @ s; ph = 0.6667 * (np.sqrt(1 - ca * ca) + (np.pi - np.arccos(ca)) * ca) / np.pi
            t = [(I[:, 0] == k) for k in (0, 1, 2)]; mean = [I[x][:, 1:].mean(0) if x.any() else [0, 0] for x in t]
            rows.append([g, el, az, ph, s[2]] + [x.mean() for x in t] + [*mean[1], *mean[2]])
            print("view %4.1f sun %d az %3d phase %.2f | soil %.2f sage %.2f tuft %.2f | sage S %.3f K %.3f | tuft S %.3f K %.3f" % (g, el, az, ph, *rows[-1][5:]))
a = np.array(rows)
for g in (1.5, 4, 12, 40, 85, None):
    b = a if g is None else a[a[:, 0] == g]
    X = np.c_[b[:, 3], b[:, 4], np.ones(len(b))]
    for nm, c in (("sage", 8), ("tuft", 10)):
        w, *_ = np.linalg.lstsq(X, b[:, c], rcond=None); print(g, nm, "S = %.3f phase %+.3f sin %+.3f" % tuple(w), "rms %.3f" % np.std(X @ w - b[:, c]), "K %.3f" % b[:, c + 1].mean())
