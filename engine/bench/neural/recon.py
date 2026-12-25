#!/usr/bin/env python3
"""Reconstruction network against render.taau, trained only on engine captures (ADR 0164).

  recon.py check DATA                      the torch copy of render.taau against the engine's own result
  recon.py parity DATA CKPT                captures made with STW_NEURAL: the shader against the torch network
  recon.py tune  DATA OUT.jsonl            render.taau's own weights tuned on the training poses (the fair rival)
  recon.py train DATA OUT [--minutes 5] [--size s|m]   resumes from OUT/last.pt
  recon.py eval  DATA OUT/last.pt OUT_DIR [--all]      held-out poses: metrics.jsonl and stills

The network never makes colour: every output pixel is a convex mix of the 3 x 3 jittered samples of
this frame and the reprojected history (raw and clipped). The network only picks the weights, and it
starts from render.taau's own weights.
"""
import argparse, json, math, random, sys, time
from pathlib import Path
import numpy as np
import torch
import torch.nn as nn
import torch.nn.functional as F

HELD = ("blanche", "lowsun", "near2", "vv009", "steppe")  # name prefixes of poses never trained on
DEV = "cuda" if torch.cuda.is_available() else "cpu"
LUMA = torch.tensor([0.2126, 0.7152, 0.0722], device=DEV)


# ---------- captures ----------
class Seq:
    def __init__(self, d):
        self.name, self.meta = d.name, json.loads((d / "meta.json").read_text())
        w, h, n = self.meta["w"], self.meta["h"], len(self.meta["frames"])
        self.w, self.h, self.n, self.cut = w, h, n, self.meta["cut"]
        self.x0, self.y0, self.fw, self.fh = (self.meta[k] for k in ("x0", "y0", "full_w", "full_h"))
        self.cur = np.memmap(d / "cur.f16", np.float16, "r", shape=(n, h, w, 3))
        self.taa = np.memmap(d / "taa.f16", np.float16, "r", shape=(n, h, w, 3))
        self.depth = np.memmap(d / "depth.f32", np.float32, "r", shape=(n, h, w, 1))
        self.motion = np.memmap(d / "motion.f16", np.float16, "r", shape=(n, h, w, 2))
        self.ref = np.memmap(d / "ref.f32", np.float32, "r", shape=(h, w, 3))
        self.mats = []
        for f in self.meta["frames"]:
            m = {k: np.array(f[k]).reshape(4, 4).T for k in ("vp", "vp_jit", "vp_prev")}
            self.mats.append((np.linalg.inv(m["vp"]), m["vp_jit"], np.linalg.inv(m["vp_jit"]), m["vp_prev"], m["vp"], np.array(f["delta"] + [0.0])))
        self.pre = [f["pre"] for f in self.meta["frames"]]
        self.ref_gain = self.pre[-1] / self.meta["pre_ref"]  # the reference in the last frame's exposure


def load(data, held):
    out = []
    for d in sorted(Path(data).iterdir()):
        if (d / "meta.json").exists() and d.name.startswith(HELD) == held:
            out.append(Seq(d))
    return out


def crop(a, y, x, h, w, pad=0):
    ys, xs = np.arange(y - pad, y + h + pad).clip(0, a.shape[0] - 1), np.arange(x - pad, x + w + pad).clip(0, a.shape[1] - 1)
    b = np.asarray(a[ys[0]:ys[-1] + 1, xs[0]:xs[-1] + 1])
    return b[ys - ys[0]][:, xs - xs[0]].astype(np.float32)


def batch(items, t, size):
    """Frame t of every (seq, y, x) crop, with its 2 pixel border and matrices."""
    h, w = size
    st = lambda f: torch.from_numpy(np.stack([f(*i) for i in items])).to(DEV, non_blocking=True)
    img = lambda k, p: st(lambda s, y, x, o: crop(getattr(s, k)[t + o], y, x, h, w, p)).permute(0, 3, 1, 2)
    return {
        "cur": img("cur", 2).nan_to_num(0).clamp(0, 6e4),  # the engine draws a rare NaN pixel; max(NaN, 0) = 0 in taau.slang
        "depth": img("depth", 2), "motion": img("motion", 2),
        "mats": [st(lambda s, y, x, o, k=k: s.mats[t + o][k]) for k in range(6)],
        "org": torch.tensor([[x + s.x0, y + s.y0] for s, y, x, _ in items], device=DEV, dtype=torch.float64),
        "full": torch.tensor([[s.fw, s.fh] for s, *_ in items], device=DEV, dtype=torch.float64),
        "gain": torch.tensor([s.pre[t + o] / s.pre[max(t + o - 1, 0)] for s, _, _, o in items], device=DEV, dtype=torch.float32).view(-1, 1, 1, 1),
    }


# ---------- the parts shared with taau.slang ----------
luma = lambda c: (c * LUMA.view(1, 3, *[1] * (c.dim() - 2))).sum(1, keepdim=True)
squash = lambda c: c / (1 + luma(c))
unsquash = lambda t: t / (1 - luma(t)).clamp(min=1e-4)


def ycocg(c):
    r, g, b = c.unbind(1)
    return torch.stack([.25 * r + .5 * g + .25 * b, .5 * r - .5 * b, -.25 * r + .5 * g - .25 * b], 1)


def rgb(c):
    y, o, g = c.unbind(1)
    return torch.stack([y + o - g, y + g, y - o - g], 1)


def fetch(img, px, mode="bilinear"):
    """img at crop pixel positions px (B, H, W, 2)."""
    h, w = img.shape[-2:]
    g = torch.stack([px[..., 0] / w * 2 - 1, px[..., 1] / h * 2 - 1], -1)
    return F.grid_sample(img, g, mode=mode, padding_mode="border", align_corners=False)


def catmull_rom(img, px):
    c = torch.floor(px - 0.5) + 0.5
    f = px - c
    w0, w1 = f * (-.5 + f * (1 - .5 * f)), 1 + f * f * (-2.5 + 1.5 * f)
    w2, w3 = f * (.5 + f * (2 - 1.5 * f)), f * f * (-.5 + .5 * f)
    w12 = w1 + w2
    p0, p12, p3 = c - 1, c + w2 / w12, c + 2
    s = lambda a, b, u, v: fetch(img, torch.stack([a[..., 0], b[..., 1]], -1)) * (u[..., 0] * v[..., 1]).unsqueeze(1)
    r = s(p12, p0, w12, w0) + s(p0, p12, w0, w12) + s(p12, p12, w12, w12) + s(p3, p12, w3, w12) + s(p12, p3, w12, w3)
    n = w12[..., 0] * w0[..., 1] + w0[..., 0] * w12[..., 1] + w12[..., 0] * w12[..., 1] + w3[..., 0] * w12[..., 1] + w12[..., 0] * w3[..., 1]
    return (r / n.unsqueeze(1)).clamp(min=0)


def gather(b):
    """What one frame offers each output pixel: 3 x 3 samples, their weights, where its history is."""
    B, _, H, W = b["cur"].shape
    H, W = H - 4, W - 4
    ys, xs = torch.meshgrid(torch.arange(H, device=DEV, dtype=torch.float64) + .5, torch.arange(W, device=DEV, dtype=torch.float64) + .5, indexing="ij")
    pc = torch.stack([xs, ys], -1)[None] + b["org"].view(B, 1, 1, 2)
    full = b["full"].view(B, 1, 1, 2)
    to_ndc = lambda p: torch.stack([p[..., 0] / full[..., 0] * 2 - 1, 1 - p[..., 1] / full[..., 1] * 2], -1)
    mul = lambda m, v: torch.einsum("bij,bhwj->bhwi", m, v)
    inv_vp, vp_jit, inv_jit, vp_prev, vp, delta = b["mats"]
    ndc, one = to_ndc(pc), torch.ones(B, H, W, 1, device=DEV, dtype=torch.float64)
    dn = mul(inv_vp, torch.cat([ndc, one, one], -1))
    cj = mul(vp_jit, torch.cat([dn[..., :3] / dn[..., 3:], one * 0], -1))
    qn = cj[..., :2] / cj[..., 3:]
    q = torch.stack([(qn[..., 0] * .5 + .5) * full[..., 0], (.5 - qn[..., 1] * .5) * full[..., 1]], -1)
    qi = torch.floor(q)
    off = (q - qi - .5).float()
    loc = (qi - b["org"].view(B, 1, 1, 2)).long() + 2  # into the padded crop
    P = W + 4
    take = lambda img, y, x: torch.gather(img.flatten(2), 2, ((loc[..., 1] + y).clamp(0, H + 3) * P + (loc[..., 0] + x).clamp(0, P - 1)).view(B, 1, -1).expand(-1, img.shape[1], -1)).view(B, -1, H, W)
    k = [(x, y) for y in (-1, 0, 1) for x in (-1, 0, 1)]
    s = torch.stack([take(b["cur"], y, x) for x, y in k], 2)  # B 3 9 H W
    d2 = torch.stack([(x - off[..., 0]) ** 2 + (y - off[..., 1]) ** 2 for x, y in k], 1)  # B 9 H W
    z = torch.stack([take(b["depth"], y, x)[:, 0] for x, y in k], 1)
    zmax, zi = z.max(1)
    kx, ky = torch.tensor([p[0] for p in k], device=DEV)[zi], torch.tensor([p[1] for p in k], device=DEV)[zi]
    mv = take(b["motion"], ky, kx).permute(0, 2, 3, 1).double()
    dpx = qi + torch.stack([kx, ky], -1) + .5
    wp = mul(inv_jit, torch.cat([to_ndc(dpx), zmax.double().unsqueeze(-1), one], -1))
    pp = mul(vp_prev, wp + delta.view(B, 1, 1, 4) * wp[..., 3:])
    pcur = mul(vp, wp)
    mot = pp[..., :2] / pp[..., 3:] - pcur[..., :2] / pcur[..., 3:] + mv
    pn = ndc + mot
    ok = ((pp[..., 3] > 1e-12) & (pn.abs() <= 1).all(-1))
    hp = torch.stack([(pn[..., 0] * .5 + .5) * full[..., 0], (.5 - pn[..., 1] * .5) * full[..., 1]], -1) - b["org"].view(B, 1, 1, 2)
    ok &= (hp[..., 0] >= 0) & (hp[..., 1] >= 0) & (hp[..., 0] <= W) & (hp[..., 1] <= H)
    speed = torch.where(ok, (mot * full * .5).norm(dim=-1).clamp(max=1e3), 0.0).float()  # after ok
    dist = (wp[..., :3].norm(dim=-1) / wp[..., 3].clamp(min=1e-9)).float()
    return {"s": s, "d2": d2, "off": off.permute(0, 3, 1, 2), "zspread": (zmax - z.min(1)[0]) / zmax.clamp(min=1e-9),
            "hp": hp.float().clamp(-4, 4e3), "ok": ok.unsqueeze(1), "speed": speed.unsqueeze(1), "dist": dist, "gain": b["gain"]}


def clip_box(g, hist_t, gamma, hist=None, rest=None):
    """History in YCoCg clipped to the 3 x 3 box of this frame (variance clipping)."""
    yc = ycocg(squash(g["s"].flatten(3)).view_as(g["s"]))
    mean, var = yc.mean(2), (yc * yc).mean(2) - yc.mean(2) ** 2
    sigma = var.clamp(min=0).sqrt()
    box = gamma * sigma
    if rest is not None:  # swarm/scout-antialias: near rest the box also holds the history's own spread
        o = [fetch(hist, g["hp"] + torch.tensor(v, device=DEV)) for v in ((-1., -1.), (1., -1.), (-1., 1.), (1., 1.))]
        h = torch.stack([hist_t] + [ycocg(squash(x * g["gain"])) for x in o], 0)
        still = 1 - (g["speed"] / rest[1]).clamp(0, 1)
        box = torch.maximum(box, still * rest[0] * h.var(0, unbiased=False).clamp(min=0).sqrt())
    r = hist_t - mean
    s = (r.abs() / box.clamp(min=1e-6)).amax(1, keepdim=True).clamp(min=1)
    return mean + r / s, sigma


def taa(g, hist, a0=0.1, a1=0.4, gamma=1.0, vmax=24.0, rest=None):
    w = torch.exp(-2.29 * g["d2"]).unsqueeze(1)
    cur = (g["s"] * w).sum(2) / w.sum(2)
    if hist is None:
        return cur
    h = catmull_rom(hist, g["hp"]) * g["gain"]
    hy, _ = clip_box(g, ycocg(squash(h)), gamma, hist, rest)
    hr = unsquash(rgb(hy))
    a = a0 + (a1 - a0) * (g["speed"] / vmax).clamp(0, 1)
    wc, wh = a / (1 + luma(cur)), (1 - a) / (1 + luma(hr))
    return torch.where(g["ok"], (cur * wc + hr * wh) / (wc + wh), cur)


# ---------- the network ----------
class Net(nn.Module):
    SIZES = {"s": (16, 16), "m": (24, 32)}

    def __init__(self, size="s"):
        super().__init__()
        a, b = self.SIZES[size]
        self.size = size
        self.c1 = nn.Conv2d(48, a, 3, padding=1)
        self.d1 = nn.Conv2d(a, b, 3, stride=2, padding=1)
        self.d2 = nn.Conv2d(b, b, 3, padding=1)
        self.d3 = nn.Conv2d(b, b, 3, padding=1)
        self.u1 = nn.Conv2d(a + b, a, 1)
        self.c2 = nn.Conv2d(a, a, 3, padding=1)
        self.out = nn.Conv2d(a, 44, 1)
        nn.init.zeros_(self.out.weight), nn.init.zeros_(self.out.bias)

    def forward(self, x):
        H, W = x.shape[-2:]
        x = F.pad(x, (0, -W % 4, 0, -H % 4), mode="replicate")
        e = F.relu(self.c1(F.pixel_unshuffle(x, 2)))
        d = F.relu(self.d3(F.relu(self.d2(F.relu(self.d1(e))))))
        u = F.interpolate(d, scale_factor=2, mode="nearest")
        u = F.relu(self.c2(F.relu(self.u1(torch.cat([e, u], 1)))))
        return F.pixel_shuffle(self.out(u), 2)[..., :H, :W]

    def blob(self):
        """Weights in the order of apps/stw/shaders/neural.slang: per layer the biases, then for every
        tap and group of 4 inputs, one float4 per output channel."""
        out = []
        for m in (self.c1, self.d1, self.d2, self.d3, self.u1, self.c2, self.out):
            w = m.weight.detach().cpu().float().numpy()  # O I ky kx
            O, I, ky, kx = w.shape
            out += [m.bias.detach().cpu().float().numpy().ravel(), w.transpose(2, 3, 1, 0).reshape(ky * kx, I // 4, 4, O).transpose(0, 1, 3, 2).ravel()]
        return np.concatenate(out).astype("<f4")

    def macs(self):
        """Multiply-adds per output pixel."""
        a, b = self.SIZES[self.size]
        return (48 * a * 9 + (a * b + 2 * b * b) * 9 / 4 + (a + b) * a + a * a * 9 + a * 44) / 4


gam = lambda c: ((c.clamp(min=0) / 0.4 + 1e-4) ** (1 / 2.2)).clamp(max=1.6)  # display-like, 1 = white


def recon(net, g, hist, n):
    """One frame. hist: last output or None; n: how many samples it holds. Returns output, samples."""
    B, _, _, H, W = g["s"].shape
    w9 = -2.29 * g["d2"]
    bh = torch.exp(w9).unsqueeze(1)
    cur = (g["s"] * bh).sum(2) / bh.sum(2)
    if hist is None:
        hist, n, ok = cur, torch.ones(B, 1, H, W, device=DEV), torch.zeros_like(g["ok"])
        h = cur
    else:
        ok = g["ok"]
        h = torch.where(ok, catmull_rom(hist, g["hp"]) * g["gain"], cur)
        n = torch.where(ok, fetch(n, g["hp"]), torch.ones_like(n))
    ht = squash(h)
    hy, sigma = clip_box(g, ycocg(ht), 1.0)
    clipped = rgb(hy)
    feat = torch.cat([gam(cur), gam(h), sigma[:, :1] * 4, torch.log2(n) / 5 * ok, torch.log1p(g["speed"]) / 3,
                      g["zspread"].unsqueeze(1).clamp(0, 1), g["off"]], 1)
    lg = net(feat)
    a = 0.1 + 0.3 * (g["speed"] / 24).clamp(0, 1)
    ph = torch.log(bh.sum(2) * (1 - a) / a)
    off = torch.where(ok, 0.0, -1e4)
    lg = lg + torch.cat([w9, ph - 3 + off, ph + off], 1)
    p = torch.softmax(lg, 1)
    t = (squash(g["s"].flatten(3)).view_as(g["s"]) * p[:, None, :9]).sum(2) + ht * p[:, 9:10] + clipped * p[:, 10:11]
    wh = p[:, 9:11].sum(1, keepdim=True)
    n2 = (1 / ((1 - wh) ** 2 + wh ** 2 / n)).clamp(1, 32).detach()
    return unsquash(t), n2


# ---------- scores ----------
def grad(x):
    return x[..., :, 1:] - x[..., :, :-1], x[..., 1:, :] - x[..., :-1, :]


def loss_fn(o, r):
    a, b = gam(o), gam(r)
    l = (a - b).abs().mean()
    for x, y in zip(grad(a), grad(b)):
        l = l + 0.5 * (x - y).abs().mean()
    return l + 0.5 * (F.avg_pool2d(a, 4) - F.avg_pool2d(b, 4)).abs().mean()


def scores(o, r, m=None):
    """Errors in display levels (0 to 255), within mask m."""
    a, b = gam(o).clamp(max=1) * 255, gam(r).clamp(max=1) * 255
    m = torch.ones_like(a[:, :1]) if m is None else m.float()
    mean = lambda x: float((x * m).sum() / (m.sum() * x.shape[1]).clamp(min=1))
    mse = mean((a - b) ** 2)
    la, lb = luma(a), luma(b)
    ga, gb = [F.pad((x[..., 1:] - x[..., :-1]).abs(), (0, 1)) for x in (la, lb)]
    return {"psnr": 10 * math.log10(255 ** 2 / max(mse, 1e-9)), "mae": mean((a - b).abs()), "sharp": float((ga * m).sum() / (gb * m).sum().clamp(min=1e-6)),
            "bias": mean(la - lb)}


def flicker(o, prev, g):
    """Change that motion does not explain, in levels: this frame against the last one moved here."""
    a, b = luma(gam(o).clamp(max=1) * 255), luma(gam(catmull_rom(prev, g["hp"]) * g["gain"]).clamp(max=1) * 255)
    m = g["ok"].float()
    return float(((a - b).abs() * m).sum() / m.sum().clamp(min=1))


# ---------- commands ----------
def run_seq(s, step, keep=False):
    """step(g, hist, state) -> out, state over a whole sequence at full size."""
    it, hist, st, fl = [(s, 0, 0, 0)], None, None, []
    for t in range(s.n):
        g = gather(batch(it, t, (s.h, s.w)))
        if t == 0 and not s.cut:
            hist, st = torch.from_numpy(np.asarray(s.taa[0], np.float32)).to(DEV).permute(2, 0, 1)[None], torch.full((1, 1, s.h, s.w), 8.0, device=DEV)
            continue
        out, st = step(g, hist, st)
        if hist is not None and t >= s.n - 4:
            fl.append(flicker(out, hist, g))
        hist = out
    return hist, g, float(np.mean(fl)) if fl else 0.0


def engine_seq(s):
    t = lambda k: torch.from_numpy(np.asarray(s.taa[k], np.float32)).to(DEV).permute(2, 0, 1)[None]
    fl = [flicker(t(k), t(k - 1), gather(batch([(s, 0, 0, 0)], k, (s.h, s.w)))) for k in range(max(1, s.n - 4), s.n)]
    return t(s.n - 1), None, float(np.mean(fl))


@torch.no_grad()
def check(a):
    for s in load(a.data, False) + load(a.data, True):
        o, g, _ = run_seq(s, lambda g, h, st: (taa(g, h), st))
        e, _, _ = engine_seq(s)
        d = (gam(o) - gam(e)).abs() * 255
        pre = s.pre + [s.meta["pre_ref"]]
        same = float(np.mean(s.cur[-1] == s.taa[-1]))
        assert s.n < 2 or same < 0.5, f"{s.name}: the input is the TAA result ({same:.2f} of it equal)"
        print(s.name, "torch against engine, levels: mean %.3f p99 %.3f" % (d.mean(), d.flatten()[::37].quantile(0.99)), "input equal to TAA %.3f," % same, "exposure drift %.2e, reference against last frame %.2e" % (max(pre) / min(pre) - 1, s.ref_gain - 1), flush=True)


@torch.no_grad()
def parity(a):
    """Captures made with STW_NEURAL=weights.bin hold the engine's network result in taa.f16."""
    net = load_net(a.ckpt)
    for s in load(a.data, False) + load(a.data, True):
        if s.cut:  # only a cut starts both from the same (empty) state
            o, _, _ = run_seq(s, lambda g, h, st: recon(net, g, h, st))
            d = (gam(o) - gam(engine_seq(s)[0])).abs() * 255
            print(s.name, "network, torch against engine, levels: mean %.3f p99 %.3f" % (d.mean(), d.flatten()[::37].quantile(0.99)), flush=True)


def load_net(ckpt):
    c = torch.load(ckpt, weights_only=True, map_location=DEV)
    net = Net(c["size"]).to(DEV)
    net.load_state_dict(c["net"])
    return net


def true_frame(s):
    """The reference in the last frame's exposure; the few NaN pixels take the TAA value."""
    r = np.array(s.ref) * np.float32(s.ref_gain)
    return np.where(np.isfinite(r), r, np.asarray(s.taa[-1], np.float32))


REFKEY = lambda s: torch.from_numpy(true_frame(s)).to(DEV).permute(2, 0, 1)[None]


@torch.no_grad()
def tune(a):
    seqs = load(a.data, False)[::3]
    done = {json.loads(l)["key"] for l in open(a.out)} if Path(a.out).exists() else set()
    for a0, vmax in ((0.05, 24.0), (0.1, 24.0), (0.1, 8.0), (0.1, 3.0)):
        for a1 in (0.1, 0.2, 0.4) if vmax == 24 else (0.4, 0.7):
            for gamma in (1.0, 1.5, 2.5) if vmax == 24 else (1.0,):
                key = f"{a0},{a1},{gamma}" + ("" if vmax == 24 else f",{vmax}")
                if key in done:
                    continue
                r = [(scores(o, REFKEY(s)), f) for s in seqs for o, _, f in [run_seq(s, lambda g, h, st: (taa(g, h, a0, a1, gamma, vmax), st))]]
                rec = {"key": key, **{k: float(np.mean([x[0][k] for x in r])) for k in r[0][0]}, "flicker": float(np.mean([x[1] for x in r]))}
                with open(a.out, "a") as f:
                    f.write(json.dumps(rec) + "\n")
                print(rec, flush=True)


def train(a):
    torch.manual_seed(a.seed), random.seed(a.seed)
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    seqs = load(a.data, False)
    for s in seqs:
        s.truth = true_frame(s)
    print(len(seqs), "training sequences", flush=True)
    net = Net(a.size).to(DEV)
    opt = torch.optim.Adam(net.parameters(), 2e-3)
    it = 0
    if (out / "last.pt").exists():
        c = torch.load(out / "last.pt", weights_only=True)
        net.load_state_dict(c["net"]), opt.load_state_dict(c["opt"])
        it = c["it"]
        random.seed(a.seed + it)
    print("parameters", sum(p.numel() for p in net.parameters()), "MAC/pixel", net.macs(), "from step", it, flush=True)
    t0, log, last = time.time(), [], time.time()
    N, S = 8, 256

    def save():
        torch.save({"net": net.state_dict(), "opt": opt.state_dict(), "it": it, "size": a.size}, out / "tmp.pt")
        (out / "tmp.pt").rename(out / "last.pt")

    from concurrent.futures import ThreadPoolExecutor
    pool = ThreadPoolExecutor(4)

    def pick():
        steps = random.choice([k for k in (1, 2, 3, 4, 6, 8) if k < max(s.n for s in seqs)])
        items = []
        while len(items) < N:
            s = random.choice(seqs)
            if s.n > steps:
                items.append((s, random.randrange(0, s.h - S), random.randrange(0, s.w - S), s.n - 1 - steps))
        cold = random.random() < 0.3  # history starts empty: the first frames after a cut or a reveal
        return items, steps, cold, [batch(items, t, (S, S)) for t in range(0 if cold else 1, steps + 1)]
    queue = [pool.submit(pick) for _ in range(6)]
    while time.time() - t0 < a.minutes * 60:
        items, steps, cold, frames = queue.pop(0).result()
        queue.append(pool.submit(pick))
        for grp in opt.param_groups:
            grp["lr"] = 2e-3 * 0.5 ** (it / a.half)
        hist, n, tl = None, None, 0.0
        if not cold:
            hist = torch.from_numpy(np.stack([crop(s.taa[o], y, x, S, S) for s, y, x, o in items])).to(DEV).permute(0, 3, 1, 2)
            n = torch.full((N, 1, S, S), 8.0, device=DEV)
        for i, b in enumerate(frames):
            torch.set_grad_enabled(i >= len(frames) - 4)  # 4 steps of history in the gradient: the 4 GB cap
            g = gather(b)
            o, n = recon(net, g, hist, n)
            if hist is not None:
                m = g["ok"].float()
                tl = tl + ((gam(o) - gam(catmull_rom(hist, g["hp"]) * g["gain"])).abs() * m).mean() / len(frames)
            hist = o
        r = torch.from_numpy(np.stack([crop(s.truth, y, x, S, S) for s, y, x, _ in items])).to(DEV).permute(0, 3, 1, 2)
        l = loss_fn(hist, r) + a.temporal * tl
        opt.zero_grad()
        l.backward()
        nn.utils.clip_grad_norm_(net.parameters(), 1.0)
        opt.step()
        it += 1
        log.append(float(l.detach()))
        if it % 100 == 0:
            rec = {"it": it, "loss": float(np.mean(log[-100:])), "s": time.time() - t0, "vram_gb": torch.cuda.max_memory_allocated() / 2 ** 30}
            with open(out / "log.jsonl", "a") as f:
                f.write(json.dumps(rec) + "\n")
            print(rec, flush=True)
        if time.time() - last > 45:
            save()
            last = time.time()
    save()
    if a.size == "s":
        net.blob().tofile(out / "weights.bin")
    pool.shutdown(wait=False, cancel_futures=True)


@torch.no_grad()
def evaluate(a):
    from PIL import Image
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    c = torch.load(a.ckpt, weights_only=True, map_location=DEV)
    net = Net(c["size"]).to(DEV)
    net.load_state_dict(c["net"])
    ways = {
        "cheap": lambda s: run_seq(s, lambda g, h, st: (taa(g, None), st)),
        "taa": engine_seq,
        "taa_rest": lambda s: run_seq(s, lambda g, h, st: (taa(g, h, rest=(3.0, 0.5)), st)),
        "net": lambda s: run_seq(s, lambda g, h, st: recon(net, g, h, st)),
    }
    if a.tuned:
        v = [float(x) for x in a.tuned.split(",")]
        ways["taa_tuned"] = lambda s: run_seq(s, lambda g, h, st: (taa(g, h, *v), st))
    rows = []
    for s in load(a.data, True) + (load(a.data, False) if a.all else []):
        r = REFKEY(s)
        dist = gather(batch([(s, 0, 0, 0)], s.n - 1, (s.h, s.w)))["dist"].unsqueeze(1)
        inner = torch.zeros_like(dist, dtype=torch.bool)
        inner[..., 20:-20, 160:-160] = True  # history from outside the window: the engine had it, the replay does not
        bands = {"all": inner, "near40m": inner & (dist < 40), "far": inner & (dist >= 40) & (dist < 5e4)}
        ims = {"ref": r}
        for k, f in ways.items():
            o, _, fl = f(s)
            ims[k] = o
            rec = {"seq": s.name, "held": s.name.startswith(HELD), "way": k, "flicker": fl, **{b: scores(o, r, m) for b, m in bands.items() if m.float().mean() > 0.02}}
            rows.append(rec)
            with open(out / "metrics.jsonl", "a") as fo:
                fo.write(json.dumps(rec) + "\n")
        for k, o in ims.items():
            Image.fromarray((gam(o)[0].clamp(0, 1) * 255 + .5).byte().permute(1, 2, 0).cpu().numpy()).save(out / f"{s.name}.{k}.jpg", quality=95, subsampling=0)
        print(s.name, " ".join(f"{x['way']} {x['all']['psnr']:.2f}/{x['flicker']:.2f}" for x in rows[-len(ways):]), flush=True)
    for held in (True, False):
        for band in ("all", "near40m", "far"):
            for k in ways:
                q = [x for x in rows if x["way"] == k and x["held"] == held and band in x]
                if q:
                    print("held" if held else "train", band, k, "n", len(q), " ".join(f"{m} {np.mean([x[band][m] for x in q]):.3f}" for m in ("psnr", "mae", "sharp", "bias")), "flicker %.3f" % np.mean([x["flicker"] for x in q]), flush=True)


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    q = p.add_subparsers(dest="cmd", required=True)
    for name, args in {"check": ["data"], "parity": ["data", "ckpt"], "tune": ["data", "out"], "train": ["data", "out"], "eval": ["data", "ckpt", "out"]}.items():
        c = q.add_parser(name)
        for x in args:
            c.add_argument(x)
        if name == "train":
            c.add_argument("--minutes", type=float, default=5)
            c.add_argument("--size", default="s")
            c.add_argument("--seed", type=int, default=164)
            c.add_argument("--temporal", type=float, default=0.15)
            c.add_argument("--half", type=float, default=1500, help="steps per halving of the learning rate")
        if name == "eval":
            c.add_argument("--all", action="store_true")
            c.add_argument("--tuned")
    a = p.parse_args()
    if DEV == "cuda":  # hard cap of 4 GB: other lanes render on this GPU
        torch.cuda.set_per_process_memory_fraction(3.6 * 2 ** 30 / torch.cuda.get_device_properties(0).total_memory)
    {"check": check, "parity": parity, "tune": tune, "train": train, "eval": evaluate}[a.cmd](a)
