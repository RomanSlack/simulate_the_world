"""Quadrature table for the visible-slope average in lakes.slang (water-lakes-0005 steps C, D).

Both water paths average facet radiance over slopes weighted by visible projected area,
w = max(v.n, v.z/4) / (n.z v.z) = max(1 - k u, 1/4), u the slope along the view azimuth and
k = |v_h| / v.z. With an explicit (resolved) slope u_e and a Gaussian residual u = u_e + sigma z,
w = max(c0 - a z, 1/4) with c0 = 1 - k u_e and a = k sigma, which splits exactly into a constant
floor and a ramp:

  w = 1/4 + a max(z* - z, 0),   z* = (c0 - 1/4) / a,
  E[w] = 1/4 + (c0 - 1/4) Phi(z*) + a phi(z*).

The floor is a plain Gaussian (3-node Gauss-Hermite); the ramp's Gauss rule depends on z* alone.
This builds, per z* from -6 to 10 in 33 steps, the 4-node Gauss rule for max(z* - z, 0) phi(z)
(Stieltjes + Golub-Welsch on a fine grid), prints it as the Rust constant `VIS_RULE` in
src/pass.rs, and checks the shader's scheme (table lerp, 4 ramp + 3 floor nodes along, 2 across,
total slope = explicit + residual node, normalised by E[w] over the total variance) against
Monte Carlo. The statistical path is the case u_e = 0 (c0 = 1).

Step C used a one-parameter table in a for the weight max(1 - a z, 1/4) and evaluated the
residual in the frame tilted to the explicit normal; that nesting left the near-field sky
reflection 5 to 13% dark (GPU per-term dump). Step D's exact composition: within 1% (CPU model).

  python3 layers/water-lakes/tools/vis_quadrature.py          # table + check
"""
import math

import numpy as np

Z = np.linspace(-12.0, 12.0, 48001)
PHI = np.exp(-Z * Z / 2.0)
N, STEPS, ZMIN, ZMAX = 4, 32, -6.0, 10.0
GH_X = (-math.sqrt(3.0), 0.0, math.sqrt(3.0))
GH_W = (1.0 / 6.0, 2.0 / 3.0, 1.0 / 6.0)


def rule(zs):
    q = np.maximum(zs - Z, 0.0) * PHI
    q /= q.sum()
    p_prev, p, nr_prev, al, be = np.zeros_like(Z), np.ones_like(Z), None, [], []
    for j in range(N):
        nr = (q * p * p).sum()
        al.append((q * Z * p * p).sum() / nr)
        if j:
            be.append(nr / nr_prev)
        p, p_prev, nr_prev = (Z - al[-1]) * p - (be[-1] if j else 0.0) * p_prev, p, nr
    x, v = np.linalg.eigh(np.diag(al) + np.diag(np.sqrt(be), 1) + np.diag(np.sqrt(be), -1))
    return x, v[0] ** 2


def table():
    return [rule(zs) for zs in np.linspace(ZMIN, ZMAX, STEPS + 1)]


def norm_cdf(x):
    return 0.5 * (1.0 + np.vectorize(math.erf)(np.asarray(x) / math.sqrt(2.0)))


def vis_mean(c0, a):
    a = np.maximum(a, 1e-9)
    zs = (c0 - 0.25) / a
    return 0.25 + (c0 - 0.25) * norm_cdf(zs) + a * np.exp(-0.5 * zs * zs) / math.sqrt(2 * math.pi), zs


def lookup(tab, zs):
    t = (np.clip(zs, ZMIN, ZMAX) - ZMIN) / (ZMAX - ZMIN) * STEPS
    i = np.minimum(t.astype(int), STEPS - 1)
    f = (t - i)[..., None]
    x = np.array([r[0] for r in tab])
    w = np.array([r[1] for r in tab])
    return x[i] * (1 - f) + x[i + 1] * f, w[i] * (1 - f) + w[i + 1] * f


def check(tab):
    nw = 1.34

    def fres(c):
        c = np.clip(c, 0, 1)
        ct = np.sqrt(np.maximum(1 - (1 - c * c) / nw**2, 0))
        return 0.5 * (((c - nw * ct) / (c + nw * ct)) ** 2 + ((nw * c - ct) / (nw * c + ct)) ** 2)

    def nrm(sx, sy):
        n = np.stack([-sx, -sy, np.ones_like(sx)], -1)
        return n / np.linalg.norm(n, axis=-1, keepdims=True)

    def parts(v, n):  # Fresnel, Fresnel x toy sky (brighter at the horizon)
        d = n @ v
        r = 2 * d[..., None] * n - v
        f = fres(d)
        return f, f * (1 + 2 * (1 - np.clip(np.maximum(r[..., 2], 0.02), 0, 1)) ** 4)

    def rad(f, fs):  # + (1 - F) x upwelling
        return fs + (1 - np.minimum(f, 1)) * 0.3

    rng = np.random.default_rng(3)
    worst = 0.0
    m = 200000
    for sde, sdr in ((0, 0.06), (0, 0.12), (0, 0.16), (0.12, 0.05), (0.08, 0.10), (0.14, 0.02)):
        for el in (40, 10, 5, 2, 1, 0.5, 0.2, 0.1, 0.03):
            v = np.array([math.cos(math.radians(el)), 0.0, math.sin(math.radians(el))])
            k = math.hypot(v[0], v[1]) / v[2]
            se = rng.normal(0, sde, (m, 2))
            n = nrm(*(se + rng.normal(0, sdr, (m, 2))).T)
            w = np.maximum(n @ v, 0.25 * v[2]) / (n[..., 2] * v[2])
            truth = (w * rad(*parts(v, n))).mean() / w.mean()
            if sde == 0:
                se = np.zeros((1, 2))
            e, zs = vis_mean(1 - k * se[:, 0], k * sdr)
            xr, wr = lookup(tab, zs)
            nodes = [(xr[:, j], (e - 0.25) * wr[:, j]) for j in range(N)]
            nodes += [(np.full(len(se), x), np.full(len(se), 0.25 * g)) for x, g in zip(GH_X, GH_W)]
            f = fs = 0.0
            for z, wq in nodes:
                for c in (-1.0, 1.0):
                    a, b = parts(v, nrm(se[:, 0] + z * sdr, se[:, 1] + c * sdr))
                    f, fs = f + 0.5 * wq * a, fs + 0.5 * wq * b
            e_tot = vis_mean(1.0, math.hypot(sde, sdr) * k)[0]
            est = (e * rad(f / e, fs / e)).mean() / e_tot
            worst = max(worst, abs(est / truth - 1))
            print(f"explicit sd {sde:.2f} residual sd {sdr:.2f} el {el:5}: {est / truth - 1:+.4f}")
    print(f"worst {worst:.4f}")


def f32(t):
    """Shortest literal that round-trips through f32 at 6 decimals (clippy excessive_precision)."""
    return np.format_float_positional(np.float32(f"{t:.6f}"), unique=True, trim="0")


if __name__ == "__main__":
    tab = table()
    # Rust constant for src/pass.rs (uploaded to the shader's `vis_rule` buffer).
    print(f"const VIS_RULE: [[f32; 4]; {2 * (STEPS + 1)}] = [")
    for x, w in tab:
        print("    [" + ", ".join(f32(t) for t in x) + "],\n    [" + ", ".join(f32(t) for t in w) + "],")
    print("];")
    check(tab)
