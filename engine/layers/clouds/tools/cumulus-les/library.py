"""Cuts clouds out of les.py output and writes cumulus-library.bin (format: src/library.rs, ADR 0183).
  python3 library.py RUN_DIR OUT.bin [--clouds 12] [--sheet sheet.jpg]"""
import argparse, glob, struct
import numpy as np
from scipy import ndimage as nd

AGES, SIDE, TALL, VOX, STEP = 8, 64, 48, 50.0, 120.0
ap = argparse.ArgumentParser()
ap.add_argument('run'); ap.add_argument('out')
ap.add_argument('--clouds', type=int, default=12); ap.add_argument('--dx', type=float, default=40.0)
ap.add_argument('--sheet'); ap.add_argument('--from', dest='t0', type=float, default=0)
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
    if any(t + (j - 3) * 2 not in fr for j in range(AGES)):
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
for r in range(a.clouds * 2):
    hi, lo = bands[r % 4], bands[r % 4 + 1]
    for f in found:
        if len(pick) < a.clouds and lo <= f[1] < hi and all(abs(f[4] - g[4]) >= 14 or np.hypot(*wrap(f[5] - shift[f[4]] - g[5] + shift[g[4]])) * dx > 1500 for g in pick):
            pick.append(f)
            break
pick.sort(key=lambda f: f[1])
C = len(pick)
vol = np.zeros((C, AGES, TALL, SIDE, SIDE), np.float32)
g = (np.arange(SIDE) + 0.5 - SIDE / 2) * VOX / dx
gz = (np.arange(TALL) + 0.5) * VOX / dx + k0 - 0.5
rr = np.hypot(*np.meshgrid(g, g)) * dx
for c, (w, area, ext, top, t, ctr) in enumerate(pick):
    for j in range(AGES):
        q = t + (j - 3) * 2
        p = ctr + shift[q] - shift[t]
        lab = label(lwp[q] > 4)
        keep = np.zeros(lab.max() + 1, bool)
        iy = np.round(p[0] + g).astype(int) % n
        ix = np.round(p[1] + g).astype(int) % n
        sub = lab[np.ix_(iy, ix)]
        for i in np.unique(sub):
            inside = ((sub == i) & (rr < 1450)).sum() * VOX**2
            keep[i] = i > 0 and inside > 0.6 * (lab == i).sum() * dx**2
        soft = nd.gaussian_filter(np.pad(keep[lab].astype(np.float32), 0), 1.0, mode='wrap')
        G = np.meshgrid(gz, p[0] + g, p[1] + g, indexing='ij')
        pad = np.pad((fr[q] * rho).astype(np.float32) * np.clip(2 * soft, 0, 1), ((0, 0), (3, 3), (3, 3)), mode='wrap')
        G[1], G[2] = G[1] % n + 3, G[2] % n + 3
        vol[c, j] = nd.map_coordinates(pad, G, order=1, cval=0)
    vol[c] *= np.clip((1580 - rr) / 130, 0, 1)
vol[:, :, :, [0, -1]] = 0; vol[:, :, :, :, [0, -1]] = 0; vol[:, :, -1] = 0
WMAX = 2.0
v8 = np.round(np.sqrt(np.clip(vol / WMAX, 0, 1)) * 255).astype(np.uint8)
head = b'STWCLIB1' + struct.pack('<5If', C, AGES, SIDE, SIDE, TALL, VOX)
ar = []
for c in range(C):
    m = v8[c] > 25
    R = float(rr[m.any((0, 1))].max() + 70)
    H = float((np.argwhere(m.any((0, 2, 3))).max() + 2) * VOX)
    ar.append((m.any(1).mean((1, 2)) * (SIDE * VOX / 1000) ** 2).round(2))
    head += struct.pack('<4f', R, H, WMAX, 0)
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
