"""Cuts clouds out of les.py output and writes cumulus-library.bin (format: src/library.rs, ADR 0183).
  python3 library.py RUN_DIR OUT.bin [--clouds 12] [--sheet sheet.jpg]"""
import argparse, glob, struct
import numpy as np
from scipy import ndimage as nd

AGES, SIDE, TALL, VOX = 8, 64, 48, 50.0
ap = argparse.ArgumentParser()
ap.add_argument('run'); ap.add_argument('out')
ap.add_argument('--clouds', type=int, default=12); ap.add_argument('--dx', type=float, default=40.0)
ap.add_argument('--rim', type=float, default=0.12, help='largest share of water cut off at the brick rim'); ap.add_argument('--step', type=int, default=2, help='minutes between ages'); ap.add_argument('--sheet'); ap.add_argument('--from', dest='t0', type=float, default=0)
a = ap.parse_args()
dx = a.dx
fr = {}
for f in sorted(glob.glob(a.run + '/ql_*.npz')):
    d = np.load(f)
    if d['t'] >= a.t0:
        fr[int(round(float(d['t']) / 60))] = d['ql']
T = sorted(fr)
nz, n, _ = fr[T[0]].shape
L = n * dx
rho = 1.02 * np.exp(-np.arange(nz) * dx / 9300)[:, None, None]  # kg/m3 above 1300 m
lwp = {t: (fr[t] * rho).sum(0) * dx for t in T}  # g/m2
levels = np.array([[(fr[t][k] > 0.02).mean() for k in range(nz)] for t in T]).mean(0)
k0 = int(np.argmax(levels > 0.25 * levels.max()))  # shared base: the first well filled level
print('frames', len(T), 'base', k0 * dx + 1300, 'm, cover', np.round([(lwp[t] > 10).mean() for t in T[::6]], 3))
# drift of the pattern between frames, summed to a path
shift = {T[0]: np.zeros(2)}
for p, q in zip(T, T[1:]):
    A, B = np.fft.rfft2(np.sqrt(lwp[p])), np.fft.rfft2(np.sqrt(lwp[q]))
    c = np.fft.irfft2(B * np.conj(A), s=(n, n))
    c = np.roll(c, (n // 2, n // 2), (0, 1))[n // 2 - 15:n // 2 + 16, n // 2 - 15:n // 2 + 16]
    m = np.array(np.unravel_index(c.argmax(), c.shape)) - 15
    shift[q] = shift[p] + m


def label(m):
    """Connected areas on the periodic map."""
    lab, k = nd.label(m, np.ones((3, 3)))
    for s in (0, 1):
        x, y = np.take(lab, 0, s), np.take(lab, -1, s)
        for i, j in zip(x, y):
            if i and j and i != j:
                lab[lab == max(i, j)] = min(i, j)
    return lab


wrap = lambda d: (d + n / 2) % n - n / 2
found = []
for t in T:
    if any(t + (j - 3) * a.step not in fr for j in range(AGES)):
        continue
    lab = label(lwp[t] > 15)
    for i in np.unique(lab)[1:]:
        yx = np.argwhere(lab == i)
        o = yx[0]
        rel = wrap(yx - o)
        area = len(yx) * (dx / 1000) ** 2
        ext = np.sqrt((wrap(rel - rel.mean(0)) ** 2).sum(1).max()) * dx
        top = np.argwhere((fr[t][:, yx[:, 0], yx[:, 1]] > 0.05).any(1)).max() * dx - k0 * dx
        if area > 0.12 and ext < 1650:
            found.append((float(lwp[t][lab == i].sum()), area, ext, top, t, (o + rel.mean(0))))
print('candidates', len(found))
# from large to small, the same share of picks per size class, never one cloud twice
found.sort(key=lambda f: -f[0])
bands = np.geomspace(max(f[1] for f in found) + 0.01, 0.15, 5)
pick = []
for r in range(160):
    hi, lo = bands[r % 4], bands[r % 4 + 1]
    for f in found:
        if len(pick) < 40 and lo <= f[1] < hi and all(abs(f[4] - g[4]) >= 6 or np.hypot(*wrap(f[5] - shift[f[4]] - g[5] + shift[g[4]])) * dx > 1500 for g in pick):
            pick.append(f)
            break
C = len(pick)
vol = np.zeros((C, AGES, TALL, SIDE, SIDE), np.float32)
g = (np.arange(SIDE) + 0.5 - SIDE / 2) * VOX / dx
gz = (np.arange(TALL) + 0.5) * VOX / dx + k0 - 0.5
rr = np.hypot(*np.meshgrid(g, g)) * dx


LAB = {}
M = 44  # half width of the cut-out read from the run (cells)


def brick(t, path):
    """The 8 ages of the cloud at path[3] at time t, and where its centre is at each age."""
    out, seen, mid = np.zeros((AGES, TALL, SIDE, SIDE), np.float32), {}, np.zeros((AGES, 2))
    for j in (3, 4, 5, 6, 7, 2, 1, 0):
        q, p = t + (j - 3) * a.step, path[j]
        lab = LAB[q] = LAB[q] if q in LAB else label(lwp[q] > 4)
        iy = np.round(p[0] + g).astype(int) % n
        ix = np.round(p[1] + g).astype(int) % n
        sub = lab[np.ix_(iy, ix)]
        # the cloud and its small companions; then whatever overlaps them a minute or two on
        k = j if j == 3 else (j - 1 if j > 3 else j + 1)
        before = rr < 1100 if j == 3 else seen[k]
        keep = np.zeros(lab.max() + 1, bool)
        for i in np.unique(sub):
            here = sub == i
            both = (here & before).sum()
            keep[i] = i > 0 and both > 0 and (both > 0.3 * here.sum() or both > 0.3 * before.sum())
        seen[j] = nd.binary_dilation(keep[sub], iterations=2)
        m = lwp[q][np.ix_(iy, ix)] * keep[sub]
        mid[j] = p + ([(m.sum(1) * g).sum() / m.sum(), (m.sum(0) * g).sum() / m.sum()] if m.sum() > 0 else mid[k] - path[k])
        o = np.floor(p).astype(int) - M
        at = np.ix_(np.arange(o[0], o[0] + 2 * M) % n, np.arange(o[1], o[1] + 2 * M) % n)
        soft = np.clip(2 * nd.gaussian_filter(keep[lab[at]].astype(np.float32), 1.0), 0, 1)
        near = fr[q][:, at[0], at[1]].astype(np.float32) * rho.astype(np.float32) * soft
        out[j] = nd.map_coordinates(near, np.meshgrid(gz, p[0] + g - o[0], p[1] + g - o[1], indexing='ij'), order=1, cval=0)
    return out, mid


lost, paths = np.zeros(C), []
for c, (w, area, ext, top, t, ctr) in enumerate(pick):
    path = np.array([ctr + shift[t + (j - 3) * a.step] - shift[t] for j in range(AGES)])
    for again in range(2):  # follow the cloud itself, on a straight path
        _, mid = brick(t, path)
        path = np.stack([np.polyval(np.polyfit(np.arange(AGES), mid[:, i], 1), np.arange(AGES)) for i in (0, 1)], 1)
    vol[c], _ = brick(t, path)
    whole = vol[c].sum()
    # a cloud larger than the brick thins towards the rim instead of being cut
    vol[c] = np.maximum(vol[c] - 0.9 * np.clip((rr - 1250) / 330, 0, 1) ** 2, 0)
    vol[c] *= np.clip((1590 - rr) / 60, 0, 1)
    lost[c] = 1 - vol[c].sum() / whole
    paths.append({t + (j - 3) * a.step: path[j] for j in range(AGES)})


def same(c, d):
    """The same cloud at another time: closer than 1.4 km at one common moment."""
    return any(np.hypot(*wrap(paths[c][m] - paths[d][m])) * dx < 1400 for m in paths[c] if m in paths[d])


best = []
for c in np.argsort(lost):  # the least cut ones first
    if len(best) < a.clouds and lost[c] < a.rim and not any(same(c, d) for d in best):
        best.append(c)
best.sort(key=lambda c: vol[c].sum())
print('water lost at the rim', np.round(lost[best], 2))
pick, vol, C = [pick[c] for c in best], vol[best], len(best)
vol[:, :, :, [0, -1]] = 0; vol[:, :, :, :, [0, -1]] = 0; vol[:, :, -1] = 0
# a little smoothing takes the crumbs of single cells away; the engine adds the detail below that
vol = nd.gaussian_filter(vol, (0, 0, 0.7, 1.0, 1.0))
WMAX = 2.0
v8 = np.round(np.sqrt(np.clip(vol / WMAX, 0, 1)) * 255).astype(np.uint8)
head = b'STWCLIB1' + struct.pack('<5If', C, AGES, SIDE, SIDE, TALL, VOX)
ar = []
for c in range(C):
    m = v8[c] > 25
    R = float(rr[m.any((0, 1))].max() + 70)
    H = float((np.argwhere(m.any((0, 2, 3))).max() + 2) * VOX)
    ar.append((m.any(1).mean((1, 2)) * (SIDE * VOX / 1000) ** 2).round(2))
    head += struct.pack('<4f', R, H, WMAX, AGES * a.step * 60.0)
    print(f'cloud {c}: t {pick[c][4]} min, radius {R:.0f} m, height {H:.0f} m, max {vol[c].max():.2f} g/m3, km2 by age', ar[-1])
print('mean area km2', np.mean(ar))
atlas = v8.transpose(2, 1, 3, 0, 4).reshape(TALL, AGES * SIDE, C * SIDE)
open(a.out, 'wb').write(head + atlas.tobytes())
print(len(head) + atlas.size, 'bytes')
if a.sheet:
    from PIL import Image
    tau = vol.sum(2) * VOX * 0.15
    front = 1 - np.exp(-(vol.sum(3) * VOX * 0.03))[:, :, ::-1]
    rows = [np.concatenate([np.concatenate(list(x[c]), 1) for c in range(C)], 0) for x in (front,)]
    Image.fromarray((rows[0] * 255).astype(np.uint8)).resize((SIDE * AGES * 3, TALL * C * 3), 3).save(a.sheet, quality=85)
