"""trees-conifer (forest1): crown placement vs terrain structure from crown_terrain_structure.py output.
Usage: crown_structure_fit.py STRUCT_DIR TRAIN_TILES TEST_TILES   (tiles comma-separated)
1. For each descriptor: crown density ratio by training-quantile bin, observed tops / expected (expected = the cell's own
   crown density summed over the bin's pixels, so cell cover is controlled), on train and on held-out test tiles.
2. A placement weight g = product of per-descriptor ratios (bins from train, normalised per cell so each cell keeps its
   count: rule 4) for the chosen descriptors; on test tiles, the density ratio it predicts vs observed and the crown pair
   correlation (pairs at distance r over pairs of the cell-density Poisson field) of real tops, of g-weighted Poisson
   tops and of plain Poisson tops."""
import sys, json
import numpy as np
D_ = sys.argv[1]; TR = sys.argv[2].split(','); TE = sys.argv[3].split(',')
DESC = ['tpi7', 'tpi30', 'tpi100', 'curv7', 'curv30', 'curv100', 'slope2', 'brk', 'gdens']; NB = 8
def load(t):
    z = np.load(f'{D_}/{t}.npz'); w = z['win'] & z['have']
    top = np.zeros(w.shape, bool); top[z['tops'][:, 0], z['tops'][:, 1]] = True
    X = {k: z[k].astype(np.float32) for k in DESC}
    ok = w & np.all([np.isfinite(X[k]) for k in DESC], 0)
    return dict(X=X, ok=ok, top=top & ok, dens=z['dens'].astype(np.float64))
TRD = [load(t) for t in TR]; TED = [load(t) for t in TE]
edges = {}
for k in DESC:
    v = np.concatenate([d['X'][k][d['ok']] for d in TRD]); edges[k] = np.quantile(v, np.linspace(0, 1, NB + 1)[1:-1])
def ratio(ds, k):
    o = np.zeros(NB); e = np.zeros(NB)
    for d in ds:
        b = np.searchsorted(edges[k], d['X'][k][d['ok']]); o += np.bincount(b[d['top'][d['ok']]], minlength=NB); e += np.bincount(b, weights=d['dens'][d['ok']], minlength=NB)
    return o / np.maximum(e, 1e-9), o
rep = {}
print('crown density ratio by training-quantile bin (low to high): train | held-out test')
for k in DESC:
    rt, ot = ratio(TRD, k); re, oe = ratio(TED, k)
    rep[k] = {'edges': edges[k].round(2).tolist(), 'train': rt.round(2).tolist(), 'test': re.round(2).tolist()}
    print(f'  {k:6s} edges {np.round(edges[k], 2)}\n         train {np.round(rt, 2)} (tops {int(ot.sum())})\n         test  {np.round(re, 2)} (tops {int(oe.sum())})')
# the chosen model: descriptors given on the command line environment, default the two strongest by train spread
spread = {k: float(np.log(np.maximum(np.array(rep[k]['train']), 1e-3)).std()) for k in DESC}
use = sorted(DESC, key=lambda k: -spread[k])[:2] if len(sys.argv) < 5 else sys.argv[4].split(',')
print('train spread of log ratio', {k: round(v, 3) for k, v in spread.items()}, '-> model uses', use)
# joint ratio over the chosen descriptors (2D bins on train), so their correlation is not double counted
def jbin(d):
    b = np.zeros(d['ok'].sum(), np.int64)
    for k in use: b = b * NB + np.searchsorted(edges[k], d['X'][k][d['ok']])
    return b
nj = NB ** len(use); o = np.zeros(nj); e = np.zeros(nj)
for d in TRD:
    b = jbin(d); o += np.bincount(b[d['top'][d['ok']]], minlength=nj); e += np.bincount(b, weights=d['dens'][d['ok']], minlength=nj)
G = np.where(e > 5, o / np.maximum(e, 1e-9), 1.0)  # bins with under 5 expected tops: 1
def weight(d):
    g = np.zeros(d['ok'].shape); g[d['ok']] = G[jbin(d)]
    return g
def pairs(pts, rb):
    if len(pts) < 2: return np.zeros(len(rb) - 1)
    h = np.zeros(len(rb) - 1)
    for n in range(0, len(pts), 2000):
        dd = np.sqrt(((pts[n:n + 2000, None, :] - pts[None, :, :]) ** 2).sum(-1)); h += np.histogram(dd[dd > 0], rb)[0]
    return h
rng = np.random.default_rng(7)
rb = np.array([2, 4, 6, 8, 12, 16, 24, 32, 48])
pr = np.zeros(len(rb) - 1); pg = np.zeros(len(rb) - 1); pc = np.zeros(len(rb) - 1); NS = 4
pred_o = {k: np.zeros(NB) for k in DESC}
for d in TED:
    lam = np.where(d['ok'], d['dens'], 0.0); g = weight(d)
    # per cell normalisation of g (cell = constant dens patch inside the window): keep each cell's expected count
    lg = lam * g  # cells are not labelled in the file: normalise per 38 m block
    J, I = np.indices(lam.shape); blk = (J // 38) * 100 + (I // 38)
    s0 = np.bincount(blk.ravel(), weights=lam.ravel()); s1 = np.bincount(blk.ravel(), weights=lg.ravel())
    lg = lg * (s0 / np.maximum(s1, 1e-12))[blk]
    for k in DESC:
        b = np.searchsorted(edges[k], d['X'][k][d['ok']]); pred_o[k] += np.bincount(b, weights=lg[d['ok']], minlength=NB)
    pr += pairs(np.argwhere(d['top']).astype(float), rb)
    for _ in range(NS):
        pg += pairs(np.argwhere(rng.random(lam.shape) < lg).astype(float), rb) / NS
        pc += pairs(np.argwhere(rng.random(lam.shape) < lam).astype(float), rb) / NS
print('held-out test: density ratio by bin, observed vs predicted by g (expected = plain cell density)')
for k in DESC:
    re, oe = ratio(TED, k); e = oe / np.maximum(re, 1e-9)
    print(f'  {k:6s} obs {np.round(re, 2)}\n         g   {np.round(pred_o[k] / np.maximum(e, 1e-9), 2)}')
    rep[k]['test_pred_g'] = (pred_o[k] / np.maximum(e, 1e-9)).round(2).tolist()
print('held-out pair correlation (pairs / plain-Poisson pairs) at r', rb.tolist())
print('  real tops ', np.round(pr / np.maximum(pc, 1), 2)); print('  g-weighted', np.round(pg / np.maximum(pc, 1), 2))
rep['pair_corr'] = {'r_edges_m': rb.tolist(), 'real': (pr / np.maximum(pc, 1)).round(2).tolist(), 'g_weighted': (pg / np.maximum(pc, 1)).round(2).tolist(), 'model': use}
json.dump(rep, open(f'{D_}/fit_report.json', 'w'), indent=1)
