"""River water near, in the middle distance and far: do the forms agree? (agree-water, rule 4)

numpy twin of the parts of rivers.slang and bedform.slang that change with the footprint: slope
budget, foam, Fresnel, sky mirror, glint, water column and bed. No stones, sheet, falls or
inlets. Prints one row per footprint: means over the reach, as the screen averages them.

  python3 agree_forms.py            the shader as it is
  python3 agree_forms.py --old      before the agree-water fixes
  python3 agree_forms.py --weight   as it is, plus the visible-area weight lakes.slang has (trial)
"""
import sys
import numpy as np

OLD = "--old" in sys.argv
WEIGHT = "--weight" in sys.argv  # trial, not in the shader: resolved slopes weighted by visible area
N = 60000
TAU = 2 * np.pi
sat = lambda x: np.clip(x, 0.0, 1.0)
lerp = lambda a, b, t: a + (b - a) * t


def sst(a, b, x):
    t = sat((x - a) / (b - a))
    return t * t * (3 - 2 * t)


def hash3(px, py, s):
    with np.errstate(over="ignore"):
        h = (px.astype(np.int64) & 0xFFFFFFFF).astype(np.uint32) * np.uint32(0x8DA6B343)
        h = h ^ (py.astype(np.int64) & 0xFFFFFFFF).astype(np.uint32) * np.uint32(0xD8163841)
        h = h ^ np.uint32(((s + 0x9E3779B9) * 0xCB1AB31F) & 0xFFFFFFFF)
        h = h ^ (h >> np.uint32(16))
        h = h * np.uint32(0x7FEB352D)
        h = h ^ (h >> np.uint32(15))
        h = h * np.uint32(0x846CA68B)
        return h ^ (h >> np.uint32(16))


def gnoise(x, y, s):
    ix, iy = np.floor(x), np.floor(y)
    fx, fy = x - ix, y - iy
    q = lambda f: f * f * f * (f * (f * 6 - 15) + 10)
    dq = lambda f: 30 * f * f * (f * (f - 2) + 1)
    ux, uy = q(fx), q(fy)
    v, gx, gy = [], [], []
    for k in range(4):
        ox, oy = k & 1, k >> 1
        a = (hash3(ix + ox, iy + oy, s) & np.uint32(0xFFFF)) / 65536 * TAU
        gx.append(np.cos(a)); gy.append(np.sin(a))
        v.append(gx[k] * (fx - ox) + gy[k] * (fy - oy))
    a, b, c, d = v
    val = a + ux * (b - a) + uy * (c - a) + ux * uy * (a - b - c + d)
    mix = lambda g: lerp(lerp(g[0], g[1], ux), lerp(g[2], g[3], ux), uy)
    return np.array([val, mix(gx) + dq(fx) * (uy * (a - b - c + d) + b - a), mix(gy) + dq(fy) * (ux * (a - b - c + d) + c - a)])


def flow_wave(e, n, lam, t, seed):
    period = 2.0 if lam > 0.1 else 1.0
    s = 0
    for k in range(2):
        ph = (t / period + 0.5 * k) % 1
        w = sst(0, 1, 1 - abs(2 * ph - 1))
        w /= np.sqrt(w * w + (1 - w) ** 2)
        s = s + w * gnoise(e / lam, n / lam, seed + k + (int(t / period + 0.5 * k) & 1023) * 31)
    return s


def bf_hash01(k):
    return (hash3(k, np.zeros_like(k), 53) & np.uint32(0xFFFF)) / 65536.0


def bedform(cyc, r):
    k = np.floor(cyc); f = cyc - k
    here = 0.1 + 0.8 * bf_hash01(k)
    past = f >= here
    frm = np.where(past, here, 0.1 + 0.8 * bf_hash01(k - 1) - 1)
    to = np.where(past, 1.1 + 0.8 * bf_hash01(k + 1), here)
    gap = (to - frm) * r["step"]; x = (f - frm) * r["step"]
    t = sat(x / gap)
    a = {2: 1.1, 4: 0.95, 1: 0.75, 5: 0.35, 3: 0.25}[r["bed"]]
    g = 6.75 * t * (1 - t) ** 2
    ratio = 1 + a * (g - 0.5625)
    u, d = max(r["u"], 0.05), max(r["d"], 0.02)
    skew = np.where((np.where(past, k, k - 1).astype(int) & 1) == 0, 1, -1) * g * {4: 0.8, 5: 0.6}.get(r["bed"], 0.4)
    lip = u / (1 - a * 0.5625)
    u1 = np.sqrt(lip**2 + 2 * 9.80665 * 0.3 * min(r["S"], 0.8) * gap)
    d1 = u * d / u1; f1 = u1 / np.sqrt(9.80665 * d1)
    brk = 0 * f1 if r["bed"] == 5 else sst(1.2, 2.6, f1)
    roller = np.maximum(4.7 * d1 * (0.5 * np.sqrt(1 + 8 * f1 * f1) - 1.5), 0.15)
    return dict(x=x, gap=gap, ratio=ratio, skew=skew, brk=brk, roller=roller, tail=u * (0.7 + min(d / 0.25, 2)))


def probit(n, p, soft2, lost):
    zp = np.arctanh(2 * np.clip(p, 0.001, 0.999) - 1) / 0.851
    return np.where(p <= 0, 0, 0.5 + 0.5 * np.tanh(0.851 * (n + zp * np.sqrt(1 + soft2)) / np.sqrt(soft2 + lost)))


def mean_fresnel(c, s2):
    s = np.sqrt(s2)
    return 0.0204 + 0.9796 * (1 - np.clip(c, 0, 1)) ** (5 * np.exp(-2.69 * s)) / (1 + 22.7 * s**1.5)


def sky(z):
    """CIE clear-sky gradation, blue overhead and pale at the horizon (irradiance about 20)."""
    w = 1 - np.exp(-0.32 / np.maximum(z, 0.02))
    return (np.array([1.6, 3.4, 7.6])[:, None] * w / 0.274 * 0.62) * np.array([1 + 1.1 * w, 1 + 0.5 * w, 1 + 0 * w])


def reach(name, bed, u, d, w, S, fr):
    f2 = fr * fr
    lam = max(TAU * d * f2 / (1 + f2 / 3), 0.05)
    step = np.clip(0.5 / (1.6 * max(S, 1e-4)), w, 2 * w) if bed in (1, 2) else 6 * w
    return dict(name=name, bed=bed, u=u, d=d, hw=w / 2, S=S, fr=fr, lam=lam, step=step)


def render(r, foot, vdir, ldir, seed=1, parts=False):
    """Mean radiance (3), foam share, slope variance and sky share at footprint `foot`."""
    g = np.random.default_rng(seed)
    s_ = g.uniform(0, 3000, N); ac = g.uniform(-0.95, 0.95, N) * r["hw"]; t = 3.3
    minor, major = foot, foot / max(vdir[2], 0.025)
    bed = r["bed"]
    cyc = s_ / r["step"]
    block = np.clip(0.45 * r["hw"], 0.3, 1.9)
    ragged = 0.55 * gnoise(ac / block, cyc / 0.7, 71)[0] + 0.22 * gnoise(ac / (0.3 * block), cyc / 0.4, 72)[0]
    b = bedform(cyc + ragged, r)
    seen = 1 - sst(0.1, 0.4, major / r["step"])
    eta = ac / r["hw"]
    ld = 1.5 * r["d"] * (1 - eta**2)
    lean = 1 + b["skew"] * eta
    dep = ld * lerp(1, b["ratio"] * lean, seen)
    sec = lerp(1, lean ** (2 / 3) / (b["ratio"] * (1 + 0.095 * b["skew"] ** 2)), seen)
    speed = r["u"] * (ld / r["d"]) ** (2 / 3) / 1.117606 * sec
    rough = sst(0.6, 1.7, sec)
    ag = sst(0.02, 0.9, 9.80665 * r["S"] * speed)
    fr = np.clip(r["fr"], 0.3, 1)
    rms2 = (0.025 * (1 + fr * fr / 3) / fr) ** 2
    svt = (1.75 * rms2 + 0.002) * lerp(1, lerp(0.75, 1.6, rough), seen)
    slope = np.zeros((2, N)); booked = np.zeros(N); lost = np.zeros(N)
    K = lambda lam, f=minor: sat((lam / max(f, 1e-3) - 2) * 0.5)
    kw = K(r["lam"]); amp = np.sqrt(2 * rms2)
    mod = gnoise(s_ / 4, ac / 4, 7)[0]
    ph = TAU * s_ / r["lam"] + 4 * mod + 1.7 * gnoise(s_ / 0.81, ac / 0.81, 29)[0]
    env = sat(0.48 + 1.6 * mod) * (0.28 + 0.72 * ag) * lerp(1, lerp(0.3, 1.1, rough) + 0.8 * b["brk"] * np.exp(-0.5 * b["x"] / b["roller"]), seen)
    on = speed > 0.23
    slope[0] += on * kw * amp * env * np.cos(ph)
    v = on * 0.5 * amp**2 * env**2
    booked += v * (kw if OLD else 1); lost += v * (1 - kw * kw)
    ripple = sat(speed / 0.5)
    packs, keeps, lam = [], [], 0.6
    for o in range(3):
        k = K(lam); a = np.sqrt(0.008 * (0.5 if o == 0 else 0.25)) * ripple
        p = k * flow_wave(s_, ac, lam, t, 11 + 2 * o) if k > 0 else np.zeros((3, N))
        packs.append(p); keeps.append(k)
        slope += a * (1 + 1.25 * ag) * p[1:]
        booked += 0.25 * a * a * (k if OLD else 1)
        lost += 0.78 * (a * (1 + 1.25 * ag)) ** 2 * (1 - k * k)
        lam *= 0.3
    boil = packs[0][0] + 0.48 * packs[1][0]
    face = foot / max(vdir[2], 0.025)
    gf, fk = K(0.054, face), K(0.022, face)
    fizz = fk * flow_wave(s_, ac, 0.022, t, 345) if fk > 0 else np.zeros((3, N))
    bub = gf * packs[2]
    slope += 0.05 * ripple * fizz[1:]
    booked += 0.002 * ripple**2 * (fk * fk if OLD else 1); lost += 0.002 * ripple**2 * (1 - fk * fk)
    # foam
    edge = 1 - 0.5 * sst(0.6, 1, abs(eta))
    left = np.maximum(b["gap"] - b["roller"], 0)
    far = b["brk"] * np.minimum((0.8 * np.minimum(1.065 * b["roller"], b["gap"]) + 0.85 * 0.34 * (0.4 * np.minimum(b["roller"], b["gap"]) + b["tail"] * (1 - np.exp(-left / b["tail"])))) / b["gap"], 0.9) * edge
    keep = sat((b["roller"] / max(face, 1e-3) - 2) * 0.5)
    lane = 1 + 3 * gnoise(ac / np.clip(0.35 * r["hw"], 0.25, 1.3), cyc / 0.7, 73)[0]
    s = b["x"] / b["roller"]
    body = 0.8 * sst(-0.08, 0.1, s) * np.exp(-1.5 * np.maximum(s - 0.35, 0) ** 2)
    trail = 0.34 * sst(0.2, 1, s) * np.exp(-np.maximum(b["x"] - b["roller"], 0) / b["tail"])
    m = b["brk"] * edge * np.maximum(lane, 0)
    near = 1 - (1 - np.minimum(body * m, 0.92)) * (1 - np.minimum(trail * m, 0.92))
    p = np.minimum(sat(0.75 * lerp(far, near, keep)), 0.8)
    kk = np.array([K(0.22, face), K(0.05, face), K(0.18, face)])
    tr_s = s_ / r["u"] - t
    c = kk[0] * gnoise(tr_s / 0.5, ac / 0.22, 61)
    strand = kk[1] * gnoise((tr_s - 0.02 * c[2]) / 0.0625, (ac + 0.02 * c[1]) / 0.05, 62)[0]
    A = np.array([0.55, 0.5, 0.25]); B = np.array([0.45, 0.42])
    n_ = (A[0] * c[0] + A[1] * strand + A[2] * packs[1][0] + B[0] * bub[0] + B[1] * fizz[0]) / 0.216
    lst = (A**2 * (1 - kk**2)).sum() + B[0] ** 2 * (1 - (gf * keeps[2]) ** 2) + B[1] ** 2 * (1 - fk**2)
    cover = np.where(p < 0.002, 0, probit(n_, p, 0.2, lst))
    fw = lerp(cover, sat(0.30 + 0.68 * np.sqrt(p)), lst)
    froth = 0.13 * c[1:] + 0.42 * packs[1][1:] + 0.40 * bub[1:] + 0.30 * fizz[1:]
    aer = cover * (1 - 0.71 * sst(0.4, 1.1, r["S"]))
    slope += (0.12 * ag + 0.42 * aer) * froth
    # share of the lumps' variance the footprint has averaged away
    fv = 0.78 * (0.0169 * (1 - kk[0] ** 2) + 0.1764 * (1 - keeps[1] ** 2) + 0.16 * (1 - (gf * keeps[2]) ** 2) + 0.09 * (1 - fk**2))
    lost += (0.12 * ag + 0.42 * aer) ** 2 * fv
    drawn = slope.var(1).sum()
    sv = np.maximum(svt - booked, 1e-3) + (0 if OLD else lost) + (0.004 + 0.012 * rough * seen) * ag
    slope[0] -= r["S"]
    # light
    inv = 1 / np.sqrt(1 + (slope**2).sum(0))
    m = np.array([-slope[0] * inv, -slope[1] * inv, inv])
    vz = np.maximum(m.T @ vdir, 1e-4); lz = m.T @ ldir
    rw = 2 * vz * m - vdir[:, None]
    mir = np.maximum(rw[2], 0.02)
    f = mean_fresnel(vz, sv)
    l_sky = sky(mir)
    h = ldir + vdir; h /= np.linalg.norm(h)
    hz = np.maximum(m.T @ h, 1e-3); tan2 = 1 / hz**2 - 1; s1 = 0.5 * sv
    pdf = np.exp(-0.5 * tan2 / s1) / (TAU * s1)
    ch = float(ldir @ h); gg = np.sqrt(1.34**2 - 1 + ch * ch)
    a_ = (gg - ch) / (gg + ch); b_ = (ch * (gg + ch) - 1) / (ch * (gg - ch) + 1); F = 0.5 * a_ * a_ * (1 + b_ * b_)

    def lam_s(z):
        import math
        z = np.clip(z, 1e-4, 1); sn = np.sqrt(np.maximum(1 - z * z, 1e-9)); q = z / (sn * np.sqrt(2 * s1))
        t_ = 1 / (1 + 0.3275911 * q); e = ((((1.061405429 * t_ - 1.453152027) * t_ + 1.421413741) * t_ - 0.284496736) * t_ + 0.254829592) * t_ * np.exp(-q * q)
        return np.where(q > 6, 0, 0.5 * (np.exp(-q * q) / (q * np.sqrt(np.pi)) - e))

    esun = np.array([100.0, 96, 88]); esky = np.array([11.0, 16, 25]); cl = ldir[2]
    glint = np.where(lz > 0, F * pdf / (1 + lam_s(lz) + lam_s(vz)) / (4 * vz * hz**4), 0)
    ed = esun * cl + esky
    w2 = 2 * r["hw"]
    clear = (1 - sst(1, 4, w2)) * (bed in (1, 2)); silt = max(float(bed == 5), sst(10, 19, w2))
    k3 = lerp(lerp(np.array([0.5, 0.35, 0.6]), np.array([0.409, 0.165, 0.331]), clear), np.array([1.218, 1.131, 1.914]), silt)
    rrs = lerp(lerp(np.array([0.004, 0.007, 0.004]), np.array([0.00157, 0.00475, 0.00209]), clear), np.array([0.0211, 0.0253, 0.0102]), silt)
    cw = lambda z: np.maximum(np.sqrt(1 - (1 - z * z) / 1.777), 0.05)
    path = np.maximum(dep, 0.01) * (1 / cw(np.clip(lz, 0, 1)) + 1 / cw(np.clip(vz, 0, 1)))
    tr = np.exp(-k3[:, None] * path)
    up = (rrs * ed)[:, None] * (1 - tr)
    foam = np.array([0.40, 0.43, 0.43])[:, None] * (0.5 + 0.5 * fw) / np.pi * (esun * cl + esky)[:, None]
    vis = np.maximum(m.T @ vdir, 0) / (inv * (vdir[2] + vdir[0] * r["S"])) if WEIGHT else 1.0
    l_sky = l_sky * vis
    water = glint * esun[:, None] + f * l_sky + (1 - f) * up
    ground = np.array([0.20, 0.17, 0.12]) * ed / np.pi
    bt = (1 - f) * tr[1] * 0.6
    coarse = 1.0 if bed in (1, 2) else (0.46 if bed == 3 else 0.0)
    show = coarse * sst(0.02, 0.09, dep) * (1 - sst(0.42, 1.1, dep)) * ((1 - sst(0.014, 0.042, major)) if OLD else 1)
    grav = GRAVEL[:, None] * np.array([1.08, 0.88, 0.50])[:, None] * ed[:, None] / np.pi
    bedl = (1 - aer) * (bt * (1 - 0.7 * show) * ground[:, None] + 0.7 * show * (1 - f) * tr * grav)
    rad = lerp(water, foam, aer) + bedl
    return dict(rad=rad.mean(1), foam=aer.mean(), foamw=(aer * (0.5 + 0.5 * fw)).mean(), var=drawn + sv.mean(), sky=(f * l_sky)[1].mean(), glint=(glint * 96).mean(), bed=bedl.mean(1), up=((1 - f) * up)[1].mean())


def gravel_mean():
    """Mean of cobble_light's albedo x shading for a high sun, over the cell (vertical light)."""
    g = np.random.default_rng(3); p = g.uniform(0, 500, (2, 200000))
    cell = np.floor(p); f = p - cell
    best = np.ones(p.shape[1]); val = np.zeros(p.shape[1]); nrm = np.zeros((2, p.shape[1]))
    for k in range(4):
        o = np.array([k & 1, k >> 1])[:, None]
        bits = hash3(cell[0] + o[0], cell[1] + o[1], 203).astype(np.int64)
        off = np.array([(bits & 255) - 127.5, ((bits >> 8) & 255) - 127.5]) / 532
        d = f - o - off; rr = 0.245 + 0.44 * ((bits >> 16) & 63) / 63
        ax = np.where((bits & 0x400000) != 0, 1.0, 0.0); ax = np.array([lerp(0.6, 0.8, ax), lerp(-0.8, 0.6, ax)])
        a = d + ax * (ax * d).sum(0) * (0.18 + 1.8 * abs(off[0] - off[1]))
        de = (d * a).sum(0) / rr**2; w = de < best
        nrm = np.where(w, a / rr, nrm); val = np.where(w, (bits >> 23) / 511, val); best = np.where(w, de, best)
    hgt = np.sqrt(np.maximum(0, 1 - best)); cov = sst(0, 0.18, 1 - best)
    rock = lerp(np.array([0.056, 0.048, 0.035])[:, None], np.array([0.173, 0.145, 0.097])[:, None], val**2)
    alb = lerp(np.array([0.046, 0.038, 0.025])[:, None], rock, cov)
    mz = (0.28 + hgt) / np.sqrt((0.66**2) * (nrm**2).sum(0) + (0.28 + hgt) ** 2)
    print("gravel: albedo", alb.mean(1).round(4), " x sun shade", (alb * lerp(0.8, mz, cov)).mean(1).round(4), " x sky shade", (alb * (0.56 + 0.44 * hgt)).mean(1).round(4))
    for e in (20, 45, 65):
        l = direction(e, 30); q = 0.28 + hgt; inv = 1 / np.sqrt(0.66**2 * (nrm**2).sum(0) + q * q)
        dif = lerp(0.8 * l[2], sat((0.66 * (nrm[0] * l[0] + nrm[1] * l[1]) + q * l[2]) * inv), cov)
        print("  sun at", e, "shade / sin", ((alb * dif).mean(1) / alb.mean(1) / l[2]).round(3))
    return (alb * lerp(0.8, mz, cov)).mean(1) * 0.8 + (alb * (0.56 + 0.44 * hgt)).mean(1) * 0.2


def direction(el, az):
    e, a = np.radians(el), np.radians(az)
    return np.array([np.cos(e) * np.cos(a), np.cos(e) * np.sin(a), np.sin(e)])


if __name__ == "__main__":
    GRAVEL = gravel_mean()
    reaches = [reach("cascade", 1, 0.482, 0.149, 1.888, 0.113, 0.394), reach("step-pool", 2, 0.397, 0.163, 2.447, 0.05, 0.316),
               reach("BCC mouth", 1, 1.0, 0.45, 9.0, 0.08, 0.48), reach("pool-riffle", 4, 0.328, 0.195, 3.649, 0.006, 0.242)]
    print("reach        view sun        foot_m   lum  /near  R/G   B/G   foam  foamw  slopevar  sky_G glint_G  bed_G  up_G")
    for r in reaches:
        for vel, sel, saz, tag in [(80, 45, 0, "above, 45"), (25, 45, 180, "25, 45 behind"), (25, 20, 0, "25, 20 front"), (8, 45, 180, "8, 45 behind")]:
            base = None
            for foot in [0.0015, 0.01, 0.03, 0.1, 0.4, 3.0]:
                o = render(r, foot, direction(vel, 0 if tag.endswith("behind") else 180), direction(sel, 0))
                c = o["rad"]; lum = c @ [0.2126, 0.7152, 0.0722]; base = base or lum
                print(f"{r['name']:12s} {tag:14s} {foot:6.3f} {lum:6.2f} {lum/base:6.2f} {c[0]/c[1]:5.2f} {c[2]/c[1]:5.2f} {o['foam']:6.3f} {o['foamw']:6.3f} {o['var']:8.4f} {o['sky']:7.2f} {o['glint']:7.2f} {o['bed'][1]:6.2f} {o['up']:5.2f}")
