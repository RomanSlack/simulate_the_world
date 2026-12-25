"""Quick look at les.py output: water path from above, vertical cuts, and a plain sun-lit side view.
  python3 view.py ql_03600.npz out.jpg [dx]"""
import sys
import numpy as np
import torch
from PIL import Image

f, out = sys.argv[1:3]
dx = float(sys.argv[3]) if len(sys.argv) > 3 else 40.0
dev = 'cuda' if torch.cuda.is_available() else 'cpu'
q = torch.tensor(np.load(f)['ql'].astype(np.float32), device=dev)  # g/kg, z y x
lev = (q > 0.02).any(2).any(1).nonzero().flatten()
if not len(lev):
    sys.exit('no cloud')
k0, k1 = int(lev[0]), int(lev[-1])
print(f, 'base', k0 * dx + 1300, 'top', k1 * dx + 1300, 'm asl, cover', float((q.sum(0) * dx > 10).float().mean()))
q = q[max(k0 - 3, 0): k1 + 6]
sig = q * 0.85e-3 * 1.5 / (1000 * 10e-6) # 1/m
tau = sig.sum(0) * dx
im = lambda a: (np.clip(a.cpu().numpy(), 0, 1) * 255).astype(np.uint8)
plan = im(1 - torch.exp(-tau / 15))
order = tau.sum(1).argsort(descending=True)[:1]
cuts = [im((q[:, int(j)] / 1.5).flip(0)) for j in torch.linspace(0, q.shape[1] - 1, 7).long()[1:-1]]
# side view along y, sun from the upper left behind the viewer: march light on the grid
ls = torch.tensor([0.7, 0.45, -0.55])  # z, x step..., direction to the sun (z, x, y)
S = torch.zeros_like(sig)
for i in range(1, 40):
    o = (ls * i * 1.3).round().int().tolist()
    r = torch.roll(sig, (-o[2], o[1]), (1, 2))
    r = torch.cat([r[o[0]:], torch.zeros_like(r[:o[0]])]) if o[0] else r
    S += r * dx * 1.3
hz = torch.linspace(0, 1, sig.shape[0], device=dev).view(-1, 1, 1)
J = 0.75 * (0.6 * torch.exp(-S) + 0.4 * torch.exp(-0.15 * S)) + 0.18 + 0.12 * hz
views = []
for y0 in (0, sig.shape[1] // 2):
    T, C = torch.ones_like(sig[:, 0]), torch.zeros_like(sig[:, 0])
    for y in range(y0, y0 + sig.shape[1] // 2):
        a = 1 - torch.exp(-sig[:, y] * dx)
        C += T * a * J[:, y]; T *= 1 - a
    rgb = torch.stack([C + T * s for s in (0.25, 0.42, 0.68)], -1)
    views.append(im((rgb.clamp(0, 1) ** 0.8).flip(0)))
W = 1536
g = lambda a: Image.fromarray(a).convert('RGB')
R = lambda i, w: i.resize((w, int(i.height * w / i.width)), 3)
parts = [R(g(v), W) for v in views] + [R(g(c), W) for c in cuts[:3]] + [R(g(plan), W // 2)]
H = sum(p.height + 4 for p in parts)
S = Image.new('RGB', (W, H)); y = 0
for p in parts:
    S.paste(p, (0, y)); y += p.height + 4
S.save(out, quality=85)
