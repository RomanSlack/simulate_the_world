# Error of half resolution (one pixel of each 2 x 2, bilinear x depth weights, nearest depth where none fits) for the
# buffers other terms write. Unit: 8-bit display levels at the picture's own brightness. python3 terms.py DIR STEM
import json, sys, numpy as np
d, st = sys.argv[1:3]; j = json.load(open(f'{d}/{st}.view.json')); w, h = j['w'], j['h']
R = lambda e, t, c: np.fromfile(f'{d}/{st}.{e}', t).reshape((h, w) + ((c,) if c > 1 else ()))
z = R('depth.f32', '<f4', 1)
ppm = np.fromfile(f'{d}/{st}.ppm', 'u1')[-w*h*3:].reshape(h, w, 3).astype('f4') / 255
lin = np.where(ppm <= .04045, ppm/12.92, ((ppm+.055)/1.055)**2.4)
enc = lambda v: 255*np.where(v <= .0031308, v*12.92, 1.055*np.clip(v, 1e-9, 1)**(1/2.4)-.055)
base = enc(lin)
def sh(a, dy, dx): # clamped shift
    return a[np.clip(np.arange(h)+dy, 0, h-1)][:, np.clip(np.arange(w)+dx, 0, w-1)]
near = z.copy(); edge = np.zeros((h, w), bool); sky = edge.copy()
for dy in (-1, 0, 1):
    for dx in (-1, 0, 1):
        q = sh(z, dy, dx); sky |= q <= 0; edge |= (q > 0) & (abs(z/np.maximum(q, 1e-30)-1) > .05)
import os; have = lambda e: os.path.exists(f'{d}/{st}.{e}')
plant = R('pre.f16x4', '<f2', 4)[..., 3] > 1.5 if have('pre.f16x4') else (edge & (z > z.max()*0)) & False
g = z > 0; dist = np.where(g, abs(j['view_proj_rte_cols'][14])/np.maximum(z, 1e-30), 0)
cl = {'plant': g & plant & ~edge & ~sky, 'edge': g & edge & ~sky, 'beside sky': g & sky, 'ground': g & ~plant & ~edge & ~sky}
Y, X = np.mgrid[0:h, 0:w]
def half(a):
    a = a.astype('f4'); a = a[..., None] if a.ndim == 2 else a
    acc = np.zeros_like(a); ws = np.zeros((h, w), 'f4'); bw = np.full((h, w), -1., 'f4'); bv = np.zeros_like(a)
    for oy in (0, 2):
        for ox in (0, 2):
            y = np.minimum((Y & ~1) + oy, (h-1) & ~1); x = np.minimum((X & ~1) + ox, (w-1) & ~1)
            b = (1-abs(y-Y)/2).clip(0)*(1-abs(x-X)/2).clip(0); q = z[y, x]
            dz = np.where(q > 0, abs(z/np.maximum(q, 1e-30)-1), 9); k = b*np.clip(1-dz*60, 0, 1)
            acc += a[y, x]*k[..., None]; ws += k; t = 1/(1+dz); m = t > bw; bw = np.where(m, t, bw); bv = np.where(m[..., None], a[y, x], bv)
    return np.where(ws[..., None] > .02, acc/np.maximum(ws, 1e-6)[..., None], bv).squeeze()
def rep(name, ratio, valid=None):
    e = abs(enc(np.minimum(lin*(ratio[..., None] if ratio.ndim == 2 else ratio), 1))-base).max(-1); s = ''
    for k, m in cl.items():
        if valid is not None: m = m & valid
        if m.sum() < 500: s += f' | {k} none'; continue
        v = np.sort(e[m]); s += f' | {k} mean {v.mean():.2f} p99 {v[int(.99*len(v))]:.1f} >3 {100*(v > 3).mean():.1f}%'
    print(f'{name:26}{s}', flush=True)
print(d, {k: f'{100*m.mean():.1f}%' for k, m in cl.items()})
sv = R('sunvis.f32', '<f4', 1); kv = lambda v: .22+.78*v
rep('sun visibility', kv(half(sv))/kv(sv))
sk = R('skyvis.u8x4', 'u1', 4)[..., 2]/255.; ks = lambda v: 1-.22+.22*v   # sky is about 22% of a sunlit pixel
rep('sky vis, sunlit', ks(half(sk))/ks(sk)); rep('sky vis, in shade', np.maximum(half(sk), .02)/np.maximum(sk, .02), sv < .2)
sun = np.array(j['sun_dir'])
if have('mnormal.f16x4'):
  mn = R('mnormal.f16x4', '<f2', 4).astype('f4'); ok = mn[..., 3] > 0; nl = lambda n: .22+.78*np.clip((n[..., :3]@sun)/np.maximum(np.linalg.norm(n[..., :3], axis=-1), 1e-6), 0, 1)
  rep('materials normal', nl(half(mn))/nl(mn), ok)
  ma = R('malb.f16x4', '<f2', 4)[..., :3].astype('f4'); rep('materials albedo', np.maximum(half(ma), .02)/np.maximum(ma, .02), ok)
  for lo, hi in ((0, 30), (30, 300), (300, 3000), (3000, 1e9)):
      far = ok & (dist >= lo) & (dist < hi)
      if far.sum() > 2000: rep(f'  albedo {lo} to {hi:.0f} m', np.maximum(half(ma), .02)/np.maximum(ma, .02), far); rep(f'  normal {lo} to {hi:.0f} m', nl(half(mn))/nl(mn), far)
  ra = R('ralb.f16x4', '<f2', 4); rep('rock albedo', np.maximum(half(ra[..., :3]), .02)/np.maximum(ra[..., :3].astype('f4'), .02), ra[..., 3] > 0)
# haze: T = exp(-3.912 d / V) from the depth of the half sample; a dark ridge (0.3 of the airlight) takes the largest change
print('view distance m, percentiles 5 50 95:', np.percentile(dist[g], [5, 50, 95]).round(1))
air = np.array([.55, .62, .72])*lin[~g].mean() if (~g).any() else np.array([.4, .45, .5])
for V in (60e3, 15e3):
    T = np.exp(-3.912*dist/V); rep(f'haze V={V/1e3:.0f} km', np.maximum(lin-(half(T)-T)[..., None]*.7*air, 1e-5)/np.maximum(lin, 1e-5))
