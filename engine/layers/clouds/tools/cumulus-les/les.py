"""Moist convection solver for the cloud library (ADR 0183).

Anelastic large-eddy simulation of fair weather cumulus over a warm dry valley floor.
Prognostic: velocity, liquid water potential temperature, total water. Cloud water comes from
saturation adjustment, no rain. Staggered (C) grid, periodic in x and y, rigid lids, 5th order
upwind-biased fluxes (their dissipation is the subgrid model), 3rd order Runge-Kutta
(Wicker and Skamarock 2002), pressure by FFT in x, y and eigenvectors in z.

  python3 les.py --out DIR --hours 1.8 [--n 256 --nz 128 --dx 40 --device cuda]

Saves a checkpoint every --chunk seconds of wall time and continues from it when run again.
From --save-from on it writes cloud water (g/kg, float16) every --save-every seconds.
"""
import argparse, json, os, sys, time
import numpy as np
import torch

G, CP, RD, RV, LV, P0 = 9.81, 1004.7, 287.04, 461.5, 2.5e6, 1e5
EPS = RD / RV


def hash01(*k):
    """Uniform in [0, 1) from integers (splitmix64)."""
    M = (1 << 64) - 1
    h = 0x9E3779B97F4A7C15
    for v in k:
        h = ((h ^ (int(v) & M)) * 0xBF58476D1CE4E5B9) & M
        h ^= h >> 27
        h = (h * 0x94D049BB133111EB) & M
        h ^= h >> 31
    return h / 2.0**64


def qsat(T, p):
    es = 611.2 * torch.exp(17.67 * (T - 273.15) / (T - 29.65))
    return EPS * es / (p - (1 - EPS) * es)


class Les:
    def __init__(s, a, snd):
        s.a = a
        s.dev = torch.device(a.device)
        s.n, s.nz, s.dx = a.n, a.nz, a.dx
        if a.lid:
            snd['theta'] = [t + 3 * min(max((h - a.lid) / 250, 0), 1) for h, t in zip(snd['z'], snd['theta'])]
        z = (np.arange(a.nz) + 0.5) * a.dx  # above the valley floor
        zf = np.arange(a.nz + 1) * a.dx
        zs = np.array(snd['z']) - snd['z'][0]
        th0, qv0 = np.interp(z, zs, snd['theta']), np.interp(z, zs, snd['qv'])
        thv = th0 * (1 + 0.608 * qv0)
        # hydrostatic reference state
        pi = np.empty(a.nz)
        pis = (snd['p0'] / P0) ** (RD / CP)
        pi[0] = pis - G / CP / thv[0] * 0.5 * a.dx
        for k in range(1, a.nz):
            pi[k] = pi[k - 1] - G / CP / (0.5 * (thv[k] + thv[k - 1])) * a.dx
        p = P0 * pi ** (CP / RD)
        rho = p / (RD * pi * thv)
        rhof = np.interp(zf, z, rho)
        rhof[0], rhof[-1] = rho[0] + 0.5 * (rho[0] - rho[1]), rho[-1] - 0.5 * (rho[-2] - rho[-1])
        T = lambda x: torch.tensor(np.asarray(x), dtype=torch.float32, device=s.dev).view(-1, 1, 1)
        s.p, s.pi, s.rho, s.rhof = T(p), T(pi), T(rho), T(rhof)
        s.thv0 = T(np.interp(zf[1:-1], z, thv))
        s.th0, s.qv0, s.z = T(th0), T(qv0), T(z)
        u0 = np.interp(z, zs, snd['u']) * a.shear
        v0 = np.interp(z, zs, snd['v']) * a.shear
        s.ug, s.vg = u0 - u0.mean(), v0 - v0.mean()  # the box moves with the mean wind
        s.u0, s.v0 = T(s.ug), T(s.vg)
        # sponge below the lid
        ztop = a.nz * a.dx
        damp = lambda q: np.where(q > ztop - 800, np.sin(0.5 * np.pi * np.clip((q - ztop + 800) / 800, 0, 1)) ** 2 / 60.0, 0)
        s.dc, s.df = T(damp(z)), T(damp(zf))
        # Poisson: (d/dz rho d/dz - k2 rho) phi = rhs, symmetrised with 1/sqrt(rho)
        A = np.zeros((a.nz, a.nz))
        for k in range(a.nz):
            for d, f in ((-1, rhof[k]), (1, rhof[k + 1])):
                if 0 <= k + d < a.nz:
                    A[k, k + d] += f
                    A[k, k] -= f
        r = 1 / np.sqrt(rho)
        lam, V = np.linalg.eigh(A * r[:, None] * r[None] / a.dx**2)
        kx = (2 - 2 * np.cos(2 * np.pi * np.fft.rfftfreq(a.n))) / a.dx**2
        ky = (2 - 2 * np.cos(2 * np.pi * np.fft.fftfreq(a.n))) / a.dx**2
        den = lam[:, None, None] - (ky[:, None] + kx[None])[None]
        den[np.abs(den) < 1e-12] = np.inf
        s.iden = torch.tensor(1 / den, dtype=torch.float32, device=s.dev)
        s.fwd = torch.tensor(V.T * r[None], dtype=torch.float32, device=s.dev)
        s.bwd = torch.tensor(r[:, None] * V, dtype=torch.float32, device=s.dev)
        s.flux = s.surface()
        s.t = 0.0
        shape = (a.nz, a.n, a.n)
        g = torch.Generator().manual_seed(a.seed)
        noise = (torch.rand(shape, generator=g) - 0.5).to(s.dev) * (s.z < 800)
        s.q = [s.u0.expand(shape).clone(), s.v0.expand(shape).clone(),
               torch.zeros((a.nz + 1, a.n, a.n), device=s.dev),
               (s.th0 + 0.2 * noise).clone(), (s.qv0 * (1 + 0.02 * noise)).clone()]

    def surface(s):
        """Relative heat flux: hashed warm spots (dry slopes, fields, bare soil), mean 1."""
        a, L = s.a, s.n * s.dx
        x = (np.arange(s.n) + 0.5) * s.dx
        f = np.zeros((s.n, s.n))
        m = max(1, int(round((L / 1000.0) ** 2 * a.spots)))
        for i in range(m):
            cx, cy = hash01(a.seed, i, 1) * L, hash01(a.seed, i, 2) * L
            r = 250 + 900 * hash01(a.seed, i, 3) ** 2
            w = 0.5 + hash01(a.seed, i, 4)
            ddx = (x - cx + L / 2) % L - L / 2
            ddy = (x - cy + L / 2) % L - L / 2
            f += w * np.exp(-(ddy[:, None] ** 2 + ddx[None] ** 2) / (r * r))
        f = 1 + a.contrast * (f - f.mean()) / f.std()
        f = np.clip(f, 0.1, 3.0)
        return torch.tensor(f / f.mean(), dtype=torch.float32, device=s.dev)

    @staticmethod
    def face(q, vel, dim):
        """vel x 5th order upwind-biased value at the face between i-1 and i (periodic)."""
        r = lambda n: torch.roll(q, n, dim)
        a0, a1 = q + r(1), q - r(1)
        b0, b1 = r(-1) + r(2), r(-1) - r(2)
        c0, c1 = r(-2) + r(3), r(-2) - r(3)
        return vel * ((37 * a0 - 8 * b0 + c0) / 60) - vel.abs() * ((10 * a1 - 5 * b1 + c1) / 60)

    @staticmethod
    def facez(q, vel):
        """The same at the nz-1 interior levels between rows, one-sided padding at the lids."""
        pad = torch.cat([q[:1], q[:1], q, q[-1:], q[-1:]])
        n = q.shape[0]
        w = lambda o: pad[2 + o: 2 + o + n - 1]  # q[i + o], i = 0 .. n-2
        a0, a1 = w(1) + w(0), w(1) - w(0)
        b0, b1 = w(2) + w(-1), w(2) - w(-1)
        c0, c1 = w(3) + w(-2), w(3) - w(-2)
        return vel * ((37 * a0 - 8 * b0 + c0) / 60) - vel.abs() * ((10 * a1 - 5 * b1 + c1) / 60)

    def cloud(s, thl, qt):
        """Saturation adjustment: cloud water and virtual potential temperature."""
        T = thl * s.pi
        qs = qsat(T, s.p)
        ql = torch.zeros_like(qt)
        for _ in range(3):  # Newton on T = Tl + L ql / cp
            Ti = T + LV / CP * ql
            qs = qsat(Ti, s.p)
            f = ql - (qt - qs)
            df = 1 + LV / CP * qs * 4302.645 / (Ti - 29.65) ** 2
            ql = torch.clamp(ql - f / df, min=0)
        th = thl + LV / CP / s.pi * ql
        return ql, th * (1 + 0.608 * (qt - ql) - ql)

    def rhs(s, q):
        u, v, w, thl, qt = q
        dx, R, Rf = s.dx, s.rho, s.rhof
        roll = torch.roll
        wi = (Rf * w)
        out = []
        for c in (thl, qt):  # cell centres
            fx, fy = s.face(c, u, 2), s.face(c, v, 1)
            t = -(roll(fx, -1, 2) - fx + roll(fy, -1, 1) - fy) / dx
            fz = torch.zeros_like(w)
            fz[1:-1] = s.facez(c, wi[1:-1])
            out.append(t - (fz[1:] - fz[:-1]) / (dx * R))
        # u at the west face, v at the south face, w at the lower face
        for i, (c, d) in enumerate(((u, 2), (v, 1))):
            ux, vy = 0.5 * (u + roll(u, 1, d)), 0.5 * (v + roll(v, 1, d))
            fx, fy = s.face(c, ux, 2), s.face(c, vy, 1)
            t = torch.zeros_like(c)
            # normal direction: flux at centres i-1 (face(c)[i] sits between c[i-1] and c[i])
            t -= (roll(fx, -1, 2) - fx + roll(fy, -1, 1) - fy) / dx
            fz = torch.zeros_like(w)
            fz[1:-1] = s.facez(c, 0.5 * (wi[1:-1] + roll(wi[1:-1], 1, d)))
            out.append(t - (fz[1:] - fz[:-1]) / (dx * R))
        wq = w[1:-1]
        uw, vw = (0.5 * (R[1:] * a[1:] + R[:-1] * a[:-1]) / Rf[1:-1] for a in (u, v))
        fx, fy = s.face(wq, uw, 2), s.face(wq, vw, 1)
        t = -(roll(fx, -1, 2) - fx + roll(fy, -1, 1) - fy) / dx
        fz = s.facez(w, 0.5 * (wi[1:] + wi[:-1]))
        tw = t - (fz[1:] - fz[:-1]) / (dx * Rf[1:-1])
        ql, thv = s.cloud(thl, qt)
        b = 0.5 * (thv[1:] + thv[:-1])
        tw = tw + G * (b - b.mean((1, 2), keepdim=True)) / s.thv0
        dthl, dqt, du, dv = out
        # surface: heat and vapour flux, drag; slow large scale drying aloft is not needed for 2 h
        H = s.a.heat / (R[0] * CP * s.pi[0]) * s.flux
        E = s.a.latent / (R[0] * LV) * (0.5 + 0.5 * s.flux)
        dthl[0] += H / dx
        dqt[0] += E / dx
        sp = torch.sqrt(u[0] ** 2 + v[0] ** 2 + 0.25)
        du[0] -= 0.006 * sp * u[0] / dx
        dv[0] -= 0.006 * sp * v[0] / dx
        # sponge, and a slow pull of the mean wind to the sounding
        dthl -= s.dc * (thl - s.th0)
        dqt -= s.dc * (qt - s.qv0)
        du -= s.dc * (u - s.u0) + (u.mean((1, 2), keepdim=True) - s.u0) / 1800
        dv -= s.dc * (v - s.v0) + (v.mean((1, 2), keepdim=True) - s.v0) / 1800
        dw = torch.zeros_like(w)
        dw[1:-1] = tw - s.df[1:-1] * wq
        return du, dv, dw, dthl, dqt

    def project(s, q):
        u, v, w = q[:3]
        dx = s.dx
        div = s.rho * (torch.roll(u, -1, 2) - u + torch.roll(v, -1, 1) - v) / dx + (s.rhof[1:] * w[1:] - s.rhof[:-1] * w[:-1]) / dx
        h = torch.fft.rfft2(div)
        sh = h.shape
        m = lambda M, x: torch.view_as_complex(torch.matmul(M, torch.view_as_real(x).reshape(sh[0], -1)).reshape(*sh, 2).contiguous())
        phi = torch.fft.irfft2(m(s.bwd, m(s.fwd, h) * s.iden), s=(s.n, s.n))
        u -= (phi - torch.roll(phi, 1, 2)) / dx
        v -= (phi - torch.roll(phi, 1, 1)) / dx
        w[1:-1] -= (phi[1:] - phi[:-1]) / dx

    def step(s):
        u, v, w = s.q[:3]
        cfl = float((u.abs().amax() + v.abs().amax() + w.abs().amax())) / s.dx
        dt = min(s.a.dtmax, 0.9 / max(cfl, 1e-6))
        q0 = s.q
        q = q0
        for f in (1 / 3, 1 / 2, 1):
            r = s.rhs(q)
            q = [a + dt * f * b for a, b in zip(q0, r)]
            s.project(q)
        s.q = q
        s.t += dt
        return dt


def main():
    ap = argparse.ArgumentParser()
    A = ap.add_argument
    A('--out', required=True); A('--sounding', default=os.path.join(os.path.dirname(os.path.abspath(__file__)), 'sounding.json'))
    A('--n', type=int, default=256); A('--nz', type=int, default=128); A('--dx', type=float, default=40.0)
    A('--hours', type=float, default=1.8); A('--save-from', type=float, default=1.0); A('--save-every', type=float, default=60.0)
    A('--heat', type=float, default=280.0); A('--latent', type=float, default=120.0)
    A('--spots', type=float, default=0.6, help='warm spots per km2'); A('--contrast', type=float, default=0.5)
    A('--shear', type=float, default=0.5); A('--dtmax', type=float, default=4.0)
    A('--lid', type=float, default=0, help='height of a 3 K fair weather inversion, m above sea level')
    A('--seed', type=int, default=183); A('--chunk', type=float, default=240.0); A('--device', default='cuda')
    a = ap.parse_args()
    os.makedirs(a.out, exist_ok=True)
    torch.set_grad_enabled(False)
    torch.set_num_threads(4)
    s = Les(a, json.load(open(a.sounding)))
    ck = os.path.join(a.out, 'state.pt')
    if os.path.exists(ck):
        d = torch.load(ck, map_location=s.dev)
        s.t, s.q = d['t'], d['q']
        print('resumed at', round(s.t), 's')
    wall, k = time.time(), 0
    nxt = max(a.save_from * 3600, (np.floor(s.t / a.save_every) + 1) * a.save_every)
    done = False
    while True:
        s.step(); k += 1
        if k % 50 == 0 or s.t >= nxt:
            ql, _ = s.cloud(s.q[3], s.q[4])
        if k % 50 == 0:
            lwp = (ql * s.rho).sum(0) * s.dx * 1000
            lev = (ql > 1e-5).sum((1, 2)).nonzero().flatten()
            zz = [float(s.z[int(i)]) for i in (lev[0], lev[-1])] if len(lev) else [0, 0]
            print(f't {s.t:6.0f} wmax {float(s.q[2].max()):5.1f} cover {float((lwp > 5).float().mean()):.3f} '
                  f'cloud {zz[0]:.0f}..{zz[1]:.0f} m qlmax {float(ql.max()) * 1e3:.2f} g/kg {(time.time() - wall) / k * 1e3:.0f} ms/step', flush=True)
            assert np.isfinite(float(s.q[2].max())), 'blew up'
        if s.t >= nxt:
            np.savez_compressed(os.path.join(a.out, f'ql_{int(round(s.t)):05d}.npz'), ql=(ql * 1e3).half().cpu().numpy(), t=s.t)
            nxt += a.save_every
        done = s.t >= a.hours * 3600
        if done or time.time() - wall > a.chunk:
            break
    torch.save({'t': s.t, 'q': s.q}, ck + '.tmp'); os.replace(ck + '.tmp', ck)
    print('done' if done else 'chunk ended', round(s.t), 's')
    sys.exit(0 if done else 3)


if __name__ == '__main__':
    main()
