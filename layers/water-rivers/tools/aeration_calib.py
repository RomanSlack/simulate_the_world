"""water-rivers-0010: numpy twin of river_aeration (shaders/rivers.slang) for calibration.

Samples the field over a synthetic reach and prints the fully aerated share (a > 0.7), the full +
partial share (a > 0.15), the reach albedo (water 0.05, dense whitewater 0.5) and the far-field
mean, to compare with Dufficy, Eaton and Moore 2024 (docs/research/creek-surface-optics.md).
The noise and hash are bit-for-bit the shader's (gnoise, hash3). Streak advection is left out
(it does not change the statistics). Run: python -I aeration_calib.py
"""
import numpy as np

M = 0xffffffff
def hash3(px,py,s):
    px=np.asarray(px,np.int64)&M; py=np.asarray(py,np.int64)&M
    h=((px*0x8da6b343)&M) ^ ((py*0xd8163841)&M) ^ (((s+0x9e3779b9)*0xcb1ab31f)&M)
    h=h&M; h^=h>>16; h=(h*0x7feb352d)&M; h^=h>>15; h=(h*0x846ca68b)&M; h^=h>>16; return h
def gnoise(x,y,s):
    ix=np.floor(x); iy=np.floor(y); fx=x-ix; fy=y-iy
    ux=fx**3*(fx*(fx*6-15)+10); uy=fy**3*(fy*(fy*6-15)+10)
    px=ix.astype(np.int64); py=iy.astype(np.int64); v=[]
    for k in range(4):
        ox,oy=k&1,k>>1
        a=(hash3(px+ox,py+oy,s)&0xffff)/65536*2*np.pi
        v.append(np.cos(a)*(fx-ox)+np.sin(a)*(fy-oy))
    va,vb,vc,vd=v
    return va+ux*(vb-va)+uy*(vc-va)+ux*uy*(va-vb-vc+vd)
def h01(k, seed=53):
    return (hash3(k, 0, seed) & 0xffff) / 65536




def smoothstep(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


EDGE = 0.08; P_CAP = (15 / 16) ** 2  # shader WW_EDGE, WW_P_CAP, WW_TH_BODY, WW_TH_LACE0, WW_TH_LACE1
TH_BODY = np.array([0.8312, 0.5038, 0.4017, 0.3295, 0.2702, 0.2177, 0.1692, 0.1231, 0.0781, 0.0331, -0.0129, -0.0613, -0.1138, -0.1736, -0.2465, -0.3507])
TH_LACE1 = np.array([0.3117, 0.1472, 0.0888, 0.0442, 0.0066, -0.0279, -0.0608, -0.0931, -0.1254, -0.1585, -0.1935, -0.2312, -0.2733, -0.3225, -0.3848, -0.4765])
TH_LACE0 = np.array([0.0, -0.0142, -0.0292, -0.0451, -0.0622, -0.0803, -0.0998, -0.1205, -0.1427, -0.1666, -0.1930, -0.2231, -0.2587, -0.3023, -0.3591, -0.4416])


def soft_th(p, tab):
    x = np.sqrt(np.clip(p, 0, 1)) * 16; i = np.minimum(np.floor(x), 14).astype(int); f = x - i
    return tab[i] + (tab[i + 1] - tab[i]) * f


P = dict(H=0.5, TAIL=0.9, CORE_SCALE=1.5, TAIL_FLOOR=0.1, FAR_C=2.0, CORE_MEAN=0.0, TAIL_MEAN=0.0)
CHUTE_W = 1.6


def chutes(across, ks, x, Lr, lip):
    """ww_chutes: max over the 3 nearest boulder chutes of step ks (tongue, tail across factor)."""
    tq = across / CHUTE_W + h01(ks, 57)
    j = np.floor(tq).astype(np.int64); best = np.zeros_like(tq); wide = np.zeros_like(tq)
    for d in (-1, 0, 1):
        h = hash3(j + d, ks, 81)
        c = j + d + 0.2 + 0.6 * (h & 0xff) / 256; w = 0.15 + 0.15 * ((h >> 8) & 0xff) / 256
        ln = 0.5 + ((h >> 16) & 0xff) / 256; st = 0.4 + 0.6 * (h >> 24) / 256
        dc = tq - c; acr = st * np.exp(-(dc / w) ** 2)
        tongue = acr if lip else acr * np.exp(-2 * (x / (Lr * ln)) ** 2)
        ww = w * (1.5 + 2.0 * np.maximum(x, 0) / Lr)
        best = np.maximum(best, tongue); wide = np.maximum(wide, st * np.exp(-(dc / ww) ** 2))
    return best, wide


def field(chain_s, across, L, d_mean, hw, I, p=P):
    """river_aeration near field (no advection: one streak phase) and the far-field value."""
    H = p['H']; Lr = 4.7 * H; Lt = 6 * (d_mean + H)
    lat = 1 - 0.5 * smoothstep(0.6, 1.0, np.abs(across) / hw)
    step_cyc = chain_s / L
    g = gnoise(across / 2.0, step_cyc / 0.7, 71)
    kc = step_cyc + p.get('WARP', 0.3) * g
    k = np.floor(kc); u = kc - k; ki = k.astype(np.int64)
    jk = 0.1 + 0.8 * h01(ki); jp = 0.1 + 0.8 * h01(ki - 1); jn = 0.1 + 0.8 * h01(ki + 1)
    x = np.where(u >= jk, (u - jk) * L, (u + 1 - jp) * L)
    xn = np.where(u >= jk, (u - 1 - jn) * L, (u - jk) * L)
    ks = np.where(u >= jk, ki, ki - 1)
    lobe, wide = chutes(across, ks, x, Lr, False)
    lip = smoothstep(-0.4, 0.0, xn) * chutes(across, ks + 1, 0.0 * x, Lr, True)[0]
    core = np.maximum(lobe, lip) * p['CORE_SCALE']
    p_core = np.clip(I * core * lat, 0, 1)
    p_tail = np.clip(I * p['TAIL'] * np.exp(-x / Lt) * lat * (p['TAIL_FLOOR'] + (1 - p['TAIL_FLOOR']) * wide), 0, 1)
    pf = 1 - (1 - p_core) * (1 - p_tail)
    n = (gnoise(chain_s / 3.6, across / 0.6, 61) + gnoise(chain_s / 1.2, across / 0.2, 63) + gnoise(chain_s / 0.4, across / 0.07, 65)) / np.sqrt(3)
    pc = np.minimum(pf, P_CAP)
    n_C = gnoise(chain_s / 3.6, across / 0.6, 61); n_c = gnoise(chain_s / 1.2, across / 0.2, 63)
    p_mod = np.clip(pf * (1 + 2.5 * n_C), 0, P_CAP)
    v_lace = -np.abs(n_c) + 0.5 * gnoise(chain_s / 0.4, across / 0.07, 65)
    a_lace = 1 - np.exp(-np.maximum(v_lace - soft_th(p_mod, TH_LACE1), 0) / EDGE)
    a_body = 1 - np.exp(-np.maximum(n - soft_th(pc, TH_BODY), 0) / EDGE)
    a = a_lace + (a_body - a_lace) * smoothstep(0.15, 0.5, pf)
    a = a + (1 - a) * np.clip((pf - P_CAP) / (1 - P_CAP), 0, 1)
    field.p_mean = float(pf.mean())
    pbar = (p['CORE_MEAN'] * Lr + p['TAIL_MEAN'] * Lt * (1 - np.exp(-L / Lt))) / L
    far = np.clip(p['FAR_C'] * (1 - np.exp(-I * pbar * lat / p['FAR_C'])), 0, 1)
    return a, far


CASES = [('BCC canyon mouth, step-pool, eD 0.79', 8.7, 0.53, 4.35, 0.85),
         ('step-pool low flow, eD 0.3', 8.7, 0.4, 4.35, 0.5),
         ('valley pool-riffle', 36, 0.6, 3, 0.05)]


def stats(p=P, n=300000):
    out = []
    for name, L, d, hw, I in CASES:
        s = np.random.default_rng(0).uniform(0, 3000, n); a_ = np.random.default_rng(1).uniform(-hw, hw, n)
        a, far = field(s, a_, L, d, hw, I, p)
        out.append((name, float((a > 0.7).mean()), field.p_mean, float(a.mean()), float((0.05 * (1 - a) + a * 0.5 * (0.5 + 0.5 * a)).mean()), float(far.mean())))
    return out


if __name__ == '__main__':
    for r in stats():
        print('%s: white(a>0.7) %.3f  mean p %.3f  mean a %.3f  albedo %.3f  far a %.3f' % r)
