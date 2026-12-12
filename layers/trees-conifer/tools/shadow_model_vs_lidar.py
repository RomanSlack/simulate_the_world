"""Usage: shadow_model_vs_lidar.py DIR [CROWNS_DIR] (prior.npz, LF16_BPS.csv and shadow/*.npy from shadow_direct_lidar.py). Stand's Boolean shadow model (CPU twin of fractions: gv, kg) vs the lidar ray-cast, class 1 face cells."""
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
TEST = [f.split('/')[-1][:-4] for f in glob.glob(sys.argv[1] + '/shadow/*.npy')]  # ray-cast tiles: held out of the crown shape
print(f'sun elevation {EL:.1f}, azimuth {AZ:.1f}; class 1 cells with ray-cast: {len(S)}')
# optional measured crown shape (crown_shape_chm.py on other tiles): per cover bin, median r / b and hc / b
BINS = [(0, 0.1), (0.1, 0.25), (0.25, 0.4), (0.4, 1)]
SH = None
if len(sys.argv) > 2:
    C = np.concatenate([np.load(f) for f in sorted(glob.glob(sys.argv[2] + '/*.npy')) if not any(t in f for t in TEST)])
    C = C[np.isfinite(C[:, 5]) & (C[:, 3] > C[:, 5] + 0.5)]
    b_ = (C[:, 3] - C[:, 5]) / 2; s_ = C[:, 4] / b_; h_ = (C[:, 5] + b_) / b_
    SH = []
    for lo_, hi_ in BINS:
        m = (C[:, 2] >= lo_) & (C[:, 2] < hi_)
        SH.append((np.median(s_[m]), np.median(h_[m]), m.sum(), np.median(C[m, 3]), np.median(C[m, 4]), np.median(C[m, 5])))
        print(f'  measured crowns, tree {lo_}-{hi_}: n {m.sum()}, H {SH[-1][3]:.1f} m, r {SH[-1][4]:.2f} m, base {SH[-1][5]:.1f} m; r/b {SH[-1][0]:.2f}, hc/b {SH[-1][1]:.2f}')
rows = []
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
    if SH is not None:  # measured shape replaces the height-mix guess (only the ratios matter to the model)
        sb = SH[next(k for k, (lo_, hi_) in enumerate(BINS) if lo_ <= tree < hi_ or hi_ == 1)]
        gv2, kg2 = fractions(cs, sb[0], 1.0, sb[1], up, l, nn, up)
        # the stand's shipped fit of the measured shape vs cover (stand.slang, trees-conifer-0028)
        rr = 1.3 + 1.6 * tree; bb = rr / (0.94 - 0.5 * tree); gv3, kg3 = fractions(cs, rr, bb, bb * (2.15 - 0.8 * tree), up, l, nn, up)
        top = 1 - kg3 / max(gv3, 1e-6)
    rows.append((shc, stand, 1 - kg2 / max(gv2, 1e-6), tree, fname, top))
A = np.array([r[:4] + (r[5],) for r in rows], float); fc = Counter(r[4] for r in rows)
print('cells', len(A), 'forms', dict(fc))
print(f'lidar tree {A[:,3].mean():.3f}; ' + (f'shipped shape fit {A[:,4].mean():.3f}' if SH else f'lidar canopy top (mix) {A[:,4].mean():.1f} m'))
print(f'shadowed share of terrain-lit ground (map view): lidar ray-cast {A[:,0].mean():.3f} | stand model, its form {A[:,1].mean():.3f} | same model, {"measured crown shape" if SH else "lidar-height form"} {A[:,2].mean():.3f}')
print('ratio stand/lidar', round(A[:,1].mean() / A[:,0].mean(), 2), ' per-cell corr', round(np.corrcoef(A[:,0], A[:,1])[0,1], 2))
for lo_, hi_ in [(0, 0.1), (0.1, 0.25), (0.25, 0.4), (0.4, 1)]:
    m = (A[:,3] >= lo_) & (A[:,3] < hi_)
    if m.sum(): print(f'  tree {lo_}-{hi_}: n {m.sum()}, lidar {A[m,0].mean():.3f}, stand {A[m,1].mean():.3f}, {"measured shape" if SH else "lidar-height form"} {A[m,2].mean():.3f}' + (f', shipped fit {A[m,4].mean():.3f}' if SH else ''))
