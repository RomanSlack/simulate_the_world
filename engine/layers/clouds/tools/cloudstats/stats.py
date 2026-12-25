"""Shape numbers of a cumulus field, the same way for solver output and for the engine's formulas.

  stats.py les DIR [--from SECONDS] | stats.py block FILE.f32 [n nz]

Solver: ql_*.npz of tools/cumulus-les/les.py (g/kg, 40 m cells). Block: examples/cu_block.rs (1/m).
Extinction and water are tied by the engine's own law: sigma = 0.1059 (lwc / 0.6 g/m3)^(2/3)."""
import sys, glob, functools
import numpy as np
from scipy import ndimage as nd
print = functools.partial(print, flush=True)
DX = 40.0
SIG1 = 1.5 * 0.6e-3 / (1000 * 8.5e-6)
THR = 0.013  # g/m3: cloud
a = sys.argv
frames, clean, per = [], None, a[1] == 'les'
if per:
    t0 = float(a[a.index('--from') + 1]) if '--from' in a else 0
    for f in sorted(glob.glob(a[2] + '/ql_*.npz')):
        d = np.load(f)
        if d['t'] >= t0:
            q = d['ql'].astype(np.float32)
            frames.append((float(d['t']), q))
    nz = frames[0][1].shape[0]
    rho = 1.02 * np.exp(-np.arange(nz) * DX / 9300)[:, None, None]
    lev = np.mean([(q > 0.02).mean((1, 2)) for _, q in frames], 0)
    k0 = int(np.argmax(lev > 0.25 * lev.max()))
    frames = [(t, (q * rho)[k0:]) for t, q in frames]
    clean = int((nz * DX - 800) / DX) - k0  # below the solver's sponge
    print('base', k0 * DX, 'm over the floor; sponge starts', clean * DX, 'm over the base')
else:
    n, nz = (int(a[3]), int(a[4])) if len(a) > 4 else (512, 64)
    s = np.fromfile(a[2], np.float32).reshape(nz, n, n)
    frames = [(0.0, 0.6 * (np.maximum(s, 0) / SIG1) ** 1.5)]
sig = lambda w: SIG1 * (w / 0.6) ** (2 / 3)


def label(m, st):
    """Connected parts, across the periodic sides for the solver."""
    lab, k = nd.label(m, st)
    if per:
        par = np.arange(k + 1)
        def root(i):
            while par[i] != i:
                i = par[i]
            return i
        for ax in (m.ndim - 1, m.ndim - 2):
            x, y = np.take(lab, 0, ax), np.take(lab, -1, ax)
            w = (x > 0) & (y > 0)
            for i, j in set(zip(x[w].tolist(), y[w].tolist())):
                p, q = sorted((root(i), root(j)))
                par[q] = p
        lab = np.array([root(i) for i in range(k + 1)])[lab]
    return lab


pc = lambda v, *q: [round(float(x), 3) for x in np.percentile(v, q)] if len(v) else []
# 1. water, extinction and area by height
H = np.arange(0, frames[0][1].shape[0])
print('z  area  | water mean p50 p90 p99 g/m3 | sigma mean 1/m | whole-field water/adiabatic later')
tot = [np.mean([(w[k] > THR).mean() for _, w in frames]) for k in H]
for k in (0, 1, 2, 3, 5, 7, 10, 12, 15, 20, 25, 30, 35, 40):
    if k >= len(H):
        break
    v = np.concatenate([w[k][w[k] > THR] for _, w in frames])
    if len(v) < 200:
        continue
    print(int((k + .5) * DX), round(tot[k] / max(tot), 3), '|', round(float(v.mean()), 3), pc(v, 50, 90, 99), '|', round(float(sig(v).mean()), 4), '*' if clean and k >= clean else '')
# 2. single clouds
st3 = np.ones((3, 3, 3))
rows, slim, prof, edge, comp, near, tau = [], [], {}, {}, {}, [], []
relief = {}
for t, w in frames[::4] if per else frames:
    m = w > THR
    tau.append((sig(w) * m).sum(0)[m.any(0)] * DX)
    lab = label(m, st3)
    cen = []
    at = np.array(np.nonzero(lab))
    of = lab[tuple(at)]
    at = at[:, np.argsort(of, kind="stable")]
    for kz, ky, kx in np.split(at, np.cumsum(np.unique(of, return_counts=True)[1])[:-1], 1):
        if len(kz) < 60:
            continue
        A = np.bincount(kz, minlength=len(H)) * (DX / 1000) ** 2
        foot = len(np.unique(ky * 100000 + kx)) * (DX / 1000) ** 2
        top, bot = kz.max() + 1, kz.min()
        if not per and (kx.min() == 0 or ky.min() == 0 or kx.max() == n - 1 or ky.max() == n - 1):
            continue
        rows.append((foot, top * DX, A.max(), A[:max(1, top)].argmax() / top, bot * DX))
        if foot > 0.3 and bot * DX < 200:
            # how flat the underside is: lowest cloudy cell of each column, over the cloud's own base
            low = np.full(m.shape[1:], 9999)
            np.minimum.at(low, (ky, kx), kz)
            e = nd.distance_transform_edt(np.pad(low < 9999, 40, mode='wrap' if per else 'constant'))[40:-40, 40:-40]
            for name, lo, hi in (('rim', 1, 3), ('inside', 4, 999)):
                relief.setdefault(name, []).append((low[(e >= lo) & (e < hi + 1)] - np.percentile(low[low < 9999], 5)) * DX)
        N = m.shape[1]
        ang = lambda q: np.angle(np.exp(2j * np.pi * q / N).mean()) * N / 2 / np.pi if per else q.mean()
        if foot > 0.1:
            cen.append((ang(ky), ang(kx)))
        if bot * DX < 200 and top >= 5:
            b = 0 if top * DX < 500 else 1 if top * DX < 1000 else 2
            u = (np.arange(top) + .5) / top
            prof.setdefault(b, []).append(np.interp((np.arange(10) + .5) / 10, u, A[:top] / A.max()))
    if len(cen) > 2:
        c = np.array(cen)
        d = c[:, None] - c[None]
        if per:
            d = (d + N / 2) % N - N / 2
        r = np.hypot(d[..., 0], d[..., 1]) * DX
        np.fill_diagonal(r, 1e9)
        near += r.min(1).tolist()
        area = (m.shape[1] * DX) ** 2
        slim.append(len(c) / area * 1e6)
    # 3. water from the edge inward, and outline, per level
    for k in (2, 5, 10, 15, 20, 25):
        if k >= len(H) or not m[k].any():
            continue
        e = nd.distance_transform_edt(np.pad(m[k], 40, mode='wrap' if per else 'constant'))[40:-40, 40:-40]
        big = label(m[k], np.ones((3, 3)))
        far = nd.maximum(e, big, np.arange(big.max() + 1))[big] if big.max() else e
        for j in range(1, 11):
            v = w[k][m[k] & (np.round(e) == j) & (far >= 6)]
            edge.setdefault(k, {}).setdefault(j, []).append(v)
        for i in range(1, big.max() + 1):
            g = big == i
            A = g.sum()
            if 40 <= A:
                P = sum((g != np.roll(g, 1, x)).sum() for x in (0, 1)) * np.pi / 4
                comp.setdefault(int(np.log2(A / 40) // 2), []).append(P / (2 * np.sqrt(np.pi * A)))
r = np.array(rows)
print('clouds', len(r), 'per km2 with foot > 0.1 km2:', np.round(np.mean(slim), 3), 'nearest neighbour m p25 50 75', pc(near, 25, 50, 75))
for lo, hi in ((0.02, .1), (.1, .3), (.3, 1), (1, 3), (3, 99)):
    q = r[(r[:, 0] >= lo) & (r[:, 0] < hi)]
    if len(q):
        D = 2 * np.sqrt(q[:, 0] / np.pi) * 1000
        print(f'foot {lo}-{hi} km2: n {len(q)}, area share {q[:, 0].sum() / r[:, 0].sum():.2f}, top m p10 50 90', pc(q[:, 1], 10, 50, 90), 'height/width p25 50 75', pc((q[:, 1] - q[:, 4]) / D, 25, 50, 75), 'base m p50 90', pc(q[:, 4], 50, 90))
print('area of one cloud by relative height (0.05 to 0.95), share of its widest level:')
for b in sorted(prof):
    print('  top', ('< 500', '500 to 1000', '> 1000')[b], 'n', len(prof[b]), np.round(np.mean(prof[b], 0), 2).tolist())
for k, v in relief.items():
    v = np.concatenate(v)
    print('underside over the base, m,', k, 'p25 50 75 90', pc(v, 25, 50, 75, 90), 'share over 100, 200, 400 m', [round(float((v > x).mean()), 2) for x in (100, 200, 400)])
print('water inward from the edge (cells of 40 m), g/m3, clouds at least 480 m wide there:')
for k in edge:
    v = {j: np.concatenate(x) for j, x in edge[k].items()}
    print('  z', int((k + .5) * DX), [round(float(v[j].mean()), 3) if len(v[j]) > 20 else None for j in v])
print('outline length over that of a circle, by slice area class:', {f'{40 * 4 ** b * .0016:.2f}-{40 * 4 ** (b + 1) * .0016:.2f} km2': [len(comp[b]), round(float(np.median(comp[b])), 2)] for b in sorted(comp)})
x = np.concatenate(tau)
print('optical depth of cloudy columns p10 25 50 75 90', pc(x, 10, 25, 50, 75, 90), 'share under 1:', round(float((x < 1).mean()), 3), 'under 3:', round(float((x < 3).mean()), 3), 'cover', round(float(np.mean([(w > THR).any(0).mean() for _, w in frames])), 3))
# 4. lives: footprints followed from minute to minute
if per and len(frames) > 10:
    foot = [label((w.sum(0) * DX) > 15, np.ones((3, 3))) for _, w in frames]
    lwp = [w.sum(0) * DX for _, w in frames]
    n = foot[0].shape[0]
    drift = []
    for p, q in zip(lwp, lwp[1:]):
        c = np.fft.irfft2(np.fft.rfft2(np.sqrt(q)) * np.conj(np.fft.rfft2(np.sqrt(p))), s=(n, n))
        i = np.unravel_index(c.argmax(), c.shape)
        drift.append([(x + n // 2) % n - n // 2 for x in i])
    cur, done = {}, []
    for f in range(len(frames)):
        lab = foot[f]
        new = {}
        prev = np.roll(foot[f - 1], drift[f - 1], (0, 1)) if f else None
        for i in np.unique(lab[lab > 0]):
            g = lab == i
            A = g.sum() * (DX / 1000) ** 2
            if A < 0.03:
                continue
            old = None
            if f:
                u, c = np.unique(prev[g], return_counts=True)
                c = c[u > 0]; u = u[u > 0]
                u = [x for x in u[np.argsort(-c)] if x in cur]
                old = u[0] if u else None
            if old is not None and cur[old][3] is not f:
                new[i] = [cur[old][0], max(cur[old][1], A), cur[old][2], None]
                cur[old][3] = f
            else:
                new[i] = [f, A, f == 0, None]
        done += [(f - v[0], v[1], v[2], False) for v in cur.values() if v[3] is not f]
        cur = new
    done += [(len(frames) - v[0], v[1], v[2], True) for v in cur.values()]
    step = (frames[-1][0] - frames[0][0]) / (len(frames) - 1) / 60
    print('run', round(step * (len(frames) - 1)), 'min; drift m/s', np.round(np.mean(drift, 0) * DX / step / 60, 2))
    for lo, hi in ((.03, .1), (.1, .3), (.3, 1), (1, 99)):
        q = [d for d in done if lo <= d[1] < hi]
        whole = [d[0] * step for d in q if not d[2] and not d[3]]
        cut = [d[0] * step for d in q if d[2] or d[3]]
        print(f'  largest area {lo}-{hi} km2: whole lives {len(whole)}, min p25 50 75', pc(whole, 25, 50, 75), 'cut by the run', len(cut), 'longest', round(max(cut + whole + [0])))
