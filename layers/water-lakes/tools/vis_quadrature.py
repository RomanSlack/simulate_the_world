"""Quadrature table for the visible-slope average in lakes.slang (water-lakes-0005 step C).

Both water paths average facet radiance over slopes weighted by visible projected area,
w = max(v.n, v.z/4) / (n.z v.z) = max(1 - a z, 1/4) with z the slope along the view azimuth in
standard deviations and a = sigma_u |v_h| / v.z. Gauss-Hermite nodes (3 x 3 before) miss the
weight's tail at grazing view, where a is large: the explicit path's normalizer came out up to
26% low and the statistical average up to 33% off at 0.1 to 1 deg elevation (CPU model below).
This builds, per t = log2(1 + a) from 0 to 14 in 33 steps, the 4-node Gauss rule for the weight
max(1 - a z, 1/4) phi(z) (Stieltjes + Golub-Welsch on a fine grid), prints it as the Rust
constant `VIS_RULE` in src/pass.rs, and checks the shader's scheme (table lerp, 4 along x 2
across) against Monte Carlo.

  python3 layers/water-lakes/tools/vis_quadrature.py          # table + check
"""
import math

import numpy as np

Z = np.linspace(-10.0, 10.0, 40001)
PHI = np.exp(-Z * Z / 2.0)
N, STEPS, TMAX = 4, 32, 14.0


def rule(a):
    q = np.maximum(1.0 - a * Z, 0.25) * PHI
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
    return [rule(2.0**t - 1.0) for t in np.linspace(0.0, TMAX, STEPS + 1)]


def lookup(tab, a):
    t = min(math.log2(1.0 + a) / TMAX, 1.0) * STEPS
    i = min(int(t), STEPS - 1)
    f = t - i
    return tab[i][0] * (1 - f) + tab[i + 1][0] * f, tab[i][1] * (1 - f) + tab[i + 1][1] * f


def check(tab):
    nw = 1.34

    def fres(c):
        c = np.clip(c, 0, 1)
        ct = np.sqrt(np.maximum(1 - (1 - c * c) / nw**2, 0))
        return 0.5 * (((c - nw * ct) / (c + nw * ct)) ** 2 + ((nw * c - ct) / (nw * c + ct)) ** 2)

    def nrm(sx, sy):
        n = np.stack([-sx, -sy, np.ones_like(sx)], -1)
        return n / np.linalg.norm(n, axis=-1, keepdims=True)

    def rad(v, n):  # Fresnel x toy sky (brighter at the horizon) + (1 - F) x upwelling
        d = n @ v
        r = 2 * d[..., None] * n - v
        f = fres(d)
        return f * (1 + 2 * (1 - np.clip(np.maximum(r[..., 2], 0.02), 0, 1)) ** 4) + (1 - f) * 0.3

    rng = np.random.default_rng(1)
    worst = 0.0
    for sd in (0.06, 0.12, 0.16):
        for el in (40, 10, 5, 2, 1, 0.5, 0.2, 0.1, 0.03):
            v = np.array([math.cos(math.radians(el)), 0.0, math.sin(math.radians(el))])
            n = nrm(rng.normal(0, sd, 400000), rng.normal(0, sd, 400000))
            w = np.maximum(n @ v, 0.25 * v[2]) / (n[..., 2] * v[2])
            truth = (w * rad(v, n)).mean() / w.mean()
            x, wx = lookup(tab, sd * math.hypot(v[0], v[1]) / v[2])
            est = sum(wu * 0.5 * rad(v, nrm(np.array(zu * sd), np.array(zc * sd))) for zu, wu in zip(x, wx) for zc in (-1.0, 1.0))
            worst = max(worst, abs(est / truth - 1))
            print(f"sd {sd:.2f} el {el:5}: {est / truth - 1:+.4f}")
    print(f"worst {worst:.4f}")


if __name__ == "__main__":
    tab = table()
    # Rust constant for src/pass.rs (uploaded to the shader's `vis_rule` buffer).
    print(f"const VIS_RULE: [[f32; 4]; {2 * (STEPS + 1)}] = [")
    for x, w in tab:
        print("    [" + ", ".join(f"{t:.6f}" for t in x) + "],\n    [" + ", ".join(f"{t:.6f}" for t in w) + "],")
    print("];")
    check(tab)
