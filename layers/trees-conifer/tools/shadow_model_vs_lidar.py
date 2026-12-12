"""Usage: shadow_model_vs_lidar.py DIR [HEIGHTS.npz] (prior.npz, LF16_BPS.csv and shadow/*.npy from shadow_direct_lidar.py). Stand's Boolean shadow model (CPU twin of fractions: gv, kg) vs the lidar ray-cast, class 1 face cells."""
import numpy as np, csv, math, glob, sys
from collections import Counter
FORMS = {'spruce-fir': (2.0, 6.0, 10.0), 'mixed conifer': (2.8, 7.0, 13.0), 'pine': (2.5, 4.0, 11.0), 'aspen-conifer': (2.3, 5.0, 10.0),
         'aspen': (2.2, 4.0, 9.0), 'maple': (2.5, 2.5, 4.5), 'oak': (2.0, 1.8, 2.2), 'mahogany': (1.8, 1.5, 2.5), 'pinyon-juniper': (2.0, 2.0, 3.0),
         'riparian': (4.0, 5.0, 10.0), 'scattered': (2.0, 3.0, 5.0)}
def form_of(name):
    h = lambda s: s in name
    if h('Riparian'): return 'riparian'
    if h('Aspen-Mixed Conifer'): return 'aspen-conifer'
    if h('Aspen'): return 'aspen'
    if h('Spruce-Fir') or h('Subalpine Limber') or h('Bristlecone'): return 'spruce-fir'
    if h('Mixed Conifer') or h('Douglas'): return 'mixed conifer'
    if h('Pine'): return 'pine'
    if h('Gambel Oak'): return 'oak'
    if h('Maple'): return 'maple'
    if h('Mahogany'): return 'mahogany'
    if h('Pinyon') or h('Juniper'): return 'pinyon-juniper'
    return 'scattered'
def norm(v): return v / np.linalg.norm(v)
def fractions(cover, r, b, hc, v, l, n, up):
    s = r / b
    sc = lambda d, k: norm(d + up * (d @ up) * (k - 1))
    v2, l2, n2 = sc(v, s), sc(l, s), sc(n, 1 / s)
    ndz = max(n @ up, 0.2)
    la = -math.log(1 - min(cover, 0.999)) * max(n2 @ up, 0.05) / ndz
    cv = max(v2 @ n2, 0.05); cl = l2 @ n2
    gv = math.exp(-la / cv)
    if cl <= 0: return gv, 0.0
    cl = max(cl, 0.05); sv, sl = 1 / cv, 1 / cl
    tv, tl = math.sqrt(max(sv * sv - 1, 0)), math.sqrt(max(sl * sl - 1, 0))
    sp = math.sqrt(max((1 - cv * cv) * (1 - cl * cl), 1e-12)); cphi = min(max((v2 @ l2 - cv * cl) / sp, -1), 1); sphi = math.sqrt(max(1 - cphi ** 2, 0))
    d2 = max(tv * tv + tl * tl - 2 * tv * tl * cphi, 0)
    h_r = hc / b * max(n2 @ up, 0.05)
    ct = min(max(h_r * math.sqrt(d2 + (tv * tl * sphi) ** 2) / (sv + sl), -1), 1); t = math.acos(ct)
    o = (t - math.sin(t) * ct) * (sv + sl) / math.pi
    return gv, min(math.exp(-la * (sv + sl - o)), gv)
def surface_cover(c, cs): return 1 - (1 - min(c, 0.999)) ** max(cs, 0.2)
def sun(lat, lon, utc_h, doy):
    g = 2 * math.pi / 365 * (doy - 1 + (utc_h - 12) / 24)
    eqt = 229.18 * (0.000075 + 0.001868 * math.cos(g) - 0.032077 * math.sin(g) - 0.014615 * math.cos(2 * g) - 0.040849 * math.sin(2 * g))
    dec = 0.006918 - 0.399912 * math.cos(g) + 0.070257 * math.sin(g) - 0.006758 * math.cos(2 * g) + 0.000907 * math.sin(2 * g) - 0.002697 * math.cos(3 * g) + 0.00148 * math.sin(3 * g)
    ha = math.radians((utc_h * 60 + eqt + 4 * lon) / 4 - 180); la = math.radians(lat)
    z = math.acos(math.sin(la) * math.sin(dec) + math.cos(la) * math.cos(dec) * math.cos(ha))
    az = math.degrees(math.atan2(math.sin(ha), math.cos(ha) * math.sin(la) - math.tan(dec) * math.cos(la))) + 180
    return 90 - math.degrees(z), az % 360
EL, AZ = sun(40.66, -111.78, 0.8667, 164)
up = np.array([0, 0, 1.0]); l = np.array([math.cos(math.radians(EL)) * math.sin(math.radians(AZ)), math.cos(math.radians(EL)) * math.cos(math.radians(AZ)), math.sin(math.radians(EL))])
names = {int(r['VALUE']): r['BPS_NAME'] for r in csv.DictReader(open(sys.argv[1] + '/LF16_BPS.csv'))}
P = np.load(sys.argv[1] + '/prior.npz'); key = lambda j, i: (j.astype(np.int64) * 100000 + i.astype(np.int64))
pidx = {k: n for n, k in enumerate(key(P['j'], P['i']))}
S = np.concatenate([np.load(f) for f in sorted(glob.glob(sys.argv[1] + '/shadow/*.npy'))])
print(f'sun elevation {EL:.1f}, azimuth {AZ:.1f}; class 1 cells with ray-cast: {len(S)}')
# optional measured canopy tops per cell (j, i, top3, top6, p90): crowns sized from each statistic
H = {}
if len(sys.argv) > 2:
    Hz = np.load(sys.argv[2])
    H = {int(a) * 100000 + int(b): (t3, t6, p9) for a, b, t3, t6, p9 in zip(Hz['j'], Hz['i'], Hz['top3'], Hz['top6'], Hz['p90'])}
HV = ['top3', 'top6 else top3', 'p90']
rows = []; hrows = []
for j, i, la_, lo_, tree, h36, hgt6, shc, sht, gshare in S:
    n_ = pidx.get(int(j) * 100000 + int(i))
    if n_ is None: continue
    sl, asp = math.radians(P['slope'][n_]), math.radians(P['aspect'][n_])
    nn = np.array([math.sin(sl) * math.sin(asp), math.sin(sl) * math.cos(asp), math.cos(sl)])
    if nn @ l <= 0.05: continue  # terrain self-shadowed: no cast-shadow question
    fname = form_of(names.get(int(P['bps'][n_]), ''))
    r, b, hc = FORMS[fname]
    cs = surface_cover(tree, nn @ up)
    gv, kg = fractions(cs, r, b, hc, up, l, nn, up)        # map view (looking down)
    stand = 1 - kg / max(gv, 1e-6)
    # lidar-informed form: crown top from the height mix (3-6 m: top 4.5; > 6 m: top 9), b ~ 0.35 top, r ~ 0.3 top
    top = (4.5 * h36 + 9.0 * hgt6) / max(h36 + hgt6, 1e-6)
    r2, b2, hc2 = 0.3 * top, 0.35 * top, top - 0.35 * top
    gv2, kg2 = fractions(cs, r2, b2, hc2, up, l, nn, up)
    rows.append((shc, stand, 1 - kg2 / max(gv2, 1e-6), tree, fname, top))
    h = H.get(int(j) * 100000 + int(i))
    if h is not None and np.isfinite(h[0]):
        sh = []
        for t in (h[0], h[1] if np.isfinite(h[1]) else h[0], h[2] if np.isfinite(h[2]) else h[0]):
            g3, k3 = fractions(cs, 0.3 * t, 0.35 * t, 0.65 * t, up, l, nn, up)
            sh.append(1 - k3 / max(g3, 1e-6))
        hrows.append((shc, stand, tree, *sh, h[0]))
A = np.array([r[:4] + (r[5],) for r in rows], float); fc = Counter(r[4] for r in rows)
print('cells', len(A), 'forms', dict(fc))
print(f'lidar tree {A[:,3].mean():.3f}; lidar canopy top (mix) {A[:,4].mean():.1f} m')
print(f'shadowed share of terrain-lit ground (map view): lidar ray-cast {A[:,0].mean():.3f} | stand model, its form {A[:,1].mean():.3f} | same model, lidar-height form {A[:,2].mean():.3f}')
print('ratio stand/lidar', round(A[:,1].mean() / A[:,0].mean(), 2), ' per-cell corr', round(np.corrcoef(A[:,0], A[:,1])[0,1], 2))
for lo_, hi_ in [(0, 0.1), (0.1, 0.25), (0.25, 0.4), (0.4, 1)]:
    m = (A[:,3] >= lo_) & (A[:,3] < hi_)
    if m.sum(): print(f'  tree {lo_}-{hi_}: n {m.sum()}, lidar {A[m,0].mean():.3f}, stand {A[m,1].mean():.3f}, lidar-height form {A[m,2].mean():.3f}')
if hrows:
    B = np.array(hrows, float)
    print(f'measured-top cells {len(B)} (mean top3 {B[:,6].mean():.1f} m): lidar {B[:,0].mean():.3f}, stand {B[:,1].mean():.3f}, ' + ', '.join(f'{v} {B[:,3+k].mean():.3f}' for k, v in enumerate(HV)))
    for lo_, hi_ in [(0, 0.1), (0.1, 0.25), (0.25, 0.4), (0.4, 1)]:
        m = (B[:,2] >= lo_) & (B[:,2] < hi_)
        if m.sum(): print(f'  tree {lo_}-{hi_}: n {m.sum()}, lidar {B[m,0].mean():.3f}, stand {B[m,1].mean():.3f}, ' + ', '.join(f'{v} {B[m,3+k].mean():.3f}' for k, v in enumerate(HV)))
