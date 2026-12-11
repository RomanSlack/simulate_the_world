#!/usr/bin/env python3
"""celestial-0009: fit the Sun and Moon series to JPL DE440 (public domain).

Every number in the generated `src/de440_series.rs` comes from a least-squares
fit to DE440 (Park, Folkner, Williams and Boggs 2021, AJ 161:105), which JPL
declares public domain ("The data provided on this site are considered public
domain", https://ssd.jpl.nasa.gov/faq.html). No coefficient and no argument
list is taken from VSOP87 or ELP/MPP02.

Coordinates. Geocentric Moon (DE440 3->301 minus 3->399) and geocentric Sun
(0->10 minus 0->3 minus 3->399), ICRS axes, rotated by the IAU 2006 J2000
obliquity (84,381.406 arcsec) about x into a fixed "J2000 ecliptic" frame, then
spherical: longitude lambda (unwrapped), latitude beta (arcsec) and distance r
(km). The time argument is T, Julian centuries TDB from J2000.

Model per coordinate:
    y(T) = poly(T) + S0(T) + T S1(T) + T^2 S2(T),
    Sk(T) = sum A sin(p0 + p1 T + p2 T^2 + p3 T^3).
Arguments are either integer combinations of the Delaunay arguments (l, l',
F, D) and the Moon's mean longitude in the J2000 frame (F + Omega - p_A), with
the argument polynomials of the IERS Conventions 2010 eq. 5.43 (Simon et al.
1994; physical constants of the lunar and solar motion) and p_A of IAU 2006,
or free frequencies (frequency analysis) for perturbations no small
combination matches (mostly planetary).

Term selection (greedy, from DE440 alone):
 1. least-squares fit of the current basis; residual r(T);
 2. Blackman-Harris windowed, 8x zero-padded FFT of r; take the strongest
    well-separated peaks;
 3. per peak, score candidates by the windowed residual energy they explain:
    the next power of T of an argument already in the basis (Poisson term,
    not for periods over a third of the span), integer Delaunay combinations
    within a quarter bin, or a free frequency; keep the simplest candidate
    within 5% of the best;
 4. repeat until the residual maximum is below the target, then optionally
    prune the smallest terms against --prune and refit.
Least squares: normal equations by default; --lstsq uses QR on the scaled
design matrix, needed over long spans where the normal equations lose
precision.

Run (venv with numpy, scipy, jplephem). The shipped table (tag fin) came from:
    PY=/data/stw/tools/venv-moon/bin/python; T=layers/celestial/tools/fit_de440.py
    W="--span 1550.01,2649.9"
    $PY -I $T fit --tag w1 --body moon --coord lon  --target 0.3  $W --step 1.75 --max-terms 1100 --lstsq
    $PY -I $T fit --tag w1 --body moon --coord lat  --target 0.25 $W --step 1.75 --max-terms 1100
    $PY -I $T fit --tag w1 --body moon --coord dist --target 0.3  $W --step 1.75 --max-terms 1100
    $PY -I $T fit --tag w1 --body sun  --coord lon  --target 0.03 $W --step 3.0
    $PY -I $T fit --tag w1 --body sun  --coord lat  --target 0.03 $W --step 3.0
    $PY -I $T fit --tag w1 --body sun  --coord dist --target 25   $W --step 3.0
    $PY -I $T fit --tag fin --from-tag w1 --body sun --coord dist --target 25 $W --step 3.0 --prune 25 --prune-edge 2
    (copy the other five w1 pickles into fin)
    $PY -I $T check --tag fin    (error vs DE440 by 50-year bin, and vs Horizons DE441 beyond)
    $PY -I $T write --tag fin    (src/de440_series.rs)
The Moon latitude and distance and the three Sun fits ran before the QR
option and the Poisson-period guard were added (Cholesky normal equations);
rerunning them with this version gives an equivalent but not identical
table. The fitted models are kept in $STW_DATA/scratch/de440_fit/fin/, from
which `write --tag fin` reproduces the committed file exactly.
Inputs: $STW_DATA/raw/celestial/jpl_de440/de440.bsp (sha256 in tools/jpl_de440_manifest.json).
Output: src/de440_series.rs; JSON summaries on stdout.
"""

import argparse
import hashlib
import json
import math
import os
import pickle
import sys

import numpy as np
import scipy.linalg

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = os.environ.get("STW_DATA", "/data/stw")
BSP = os.path.join(DATA, "raw", "celestial", "jpl_de440", "de440.bsp")
MANIFEST = os.path.join(HERE, "jpl_de440_manifest.json")
OUT = os.path.join(HERE, "..", "src", "de440_series.rs")
CACHE = os.path.join(DATA, "scratch", "de440_fit")
# Horizons (DE441) vectors outside the DE440 span, every 1,111 days (evaluation only)
HORIZONS_OUTSIDE = os.path.join(DATA, "raw", "celestial", "horizons", "de441_outside")

AS = math.pi / 648000.0
DEG = math.pi / 180.0
J2000 = 2451545.0
EPS0 = 84381.406 * AS  # IAU 2006 mean obliquity at J2000 (frame definition only)

# Argument polynomials, rad and rad per century^k, k = 0..3.
# IERS Conventions 2010 eq. 5.43 (Simon et al. 1994), T^4 dropped.
_L = [134.96340251 * DEG, 1717915923.2178 * AS, 31.8792 * AS, 0.051635 * AS]
_LP = [357.52910918 * DEG, 129596581.0481 * AS, -0.5532 * AS, 0.000136 * AS]
_F = [93.27209062 * DEG, 1739527262.8478 * AS, -12.7512 * AS, -0.001037 * AS]
_D = [297.85019547 * DEG, 1602961601.2090 * AS, -6.3706 * AS, 0.006593 * AS]
_OM = [125.04455501 * DEG, -6962890.5431 * AS, 7.4722 * AS, 0.007702 * AS]
# IAU 2006 general precession in longitude p_A (Capitaine et al. 2003).
_PA = [0.0, 5028.796195 * AS, 1.1054348 * AS, 0.00007964 * AS]
# Moon's mean longitude referred to the fixed J2000 frame.
_LM = [f + o - p for f, o, p in zip(_F, _OM, _PA)]
# Sun's mean longitude in the same frame: L_moon - D.
_LS = [a - b for a, b in zip(_LM, _D)]

BASES = {
    # name: (fundamental polynomials, multiplier ranges, complexity weights)
    "moon": ([_D, _L, _LP, _F, _LM], [(-10, 10), (-6, 6), (-6, 6), (-6, 6), (-1, 1)], [1, 1, 1, 1, 2]),
    "sun": ([_LP, _LS, _D, _L, _F], [(-8, 8), (-2, 2), (-3, 3), (-2, 2), (-2, 2)], [1, 2, 1, 1, 1]),
}
BASIS_NAMES = {"moon": ["D", "l", "l'", "F", "Lm"], "sun": ["l'", "Ls", "D", "l", "F"]}


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def check_manifest():
    digest = sha256(BSP)
    if os.path.exists(MANIFEST):
        want = json.load(open(MANIFEST))["files"]["de440.bsp"]["sha256"]
        if want != digest:
            sys.exit(f"de440.bsp sha256 {digest} != manifest {want}")
    return digest


def positions(body, jd):
    """Geocentric position (km, ICRS) from DE440 at TDB Julian dates."""
    from jplephem.spk import SPK

    spk = SPK.open(BSP)
    out = np.empty((len(jd), 3))
    step = 200_000
    for i in range(0, len(jd), step):
        j = jd[i:i + step]
        earth = spk[3, 399].compute(j)
        if body == "moon":
            p = spk[3, 301].compute(j) - earth
        else:
            p = spk[0, 10].compute(j) - spk[0, 3].compute(j) - earth
        out[i:i + step] = p.T
    spk.close()
    return out


def to_spherical(xyz):
    c, s = math.cos(EPS0), math.sin(EPS0)
    x, y, z = xyz[:, 0], c * xyz[:, 1] + s * xyz[:, 2], -s * xyz[:, 1] + c * xyz[:, 2]
    r = np.sqrt(x * x + y * y + z * z)
    lam = np.unwrap(np.arctan2(y, x))
    beta = np.arcsin(z / r)
    return lam / AS, beta / AS, r


def polyval(c, t):
    out = np.zeros_like(t)
    for k in reversed(c):
        out = out * t + k
    return out


class Dictionary:
    """Integer combinations of the fundamental arguments, sorted by frequency."""

    def __init__(self, body):
        polys, ranges, weights = BASES[body]
        self.polys = np.array(polys)  # (n_fund, 4)
        grids = np.meshgrid(*[np.arange(a, b + 1) for a, b in ranges], indexing="ij")
        m = np.stack([g.ravel() for g in grids], -1)
        w1 = m @ self.polys[:, 1]
        # canonical sign: positive frequency
        m = np.where((w1 < 0)[:, None], -m, m)
        w1 = np.abs(w1)
        keep = w1 > 1e-9
        m, w1 = m[keep], w1[keep]
        m, idx = np.unique(m, axis=0, return_index=True)
        w1 = m @ self.polys[:, 1]
        order = np.argsort(w1)
        self.m, self.w1 = m[order], w1[order]
        self.cx = np.abs(self.m) @ np.array(weights)

    def candidates(self, w, tol):
        lo, hi = np.searchsorted(self.w1, [w - tol, w + tol])
        return range(lo, hi)

    def arg_poly(self, m):
        return np.asarray(m) @ self.polys  # (4,)


def solve_normal(G, b):
    """Least squares from the normal equations, robust to near-collinear
    columns (polynomial vs very low frequencies over long spans): column
    scaling, then a pseudo-inverse dropping eigenvalues under 1e-13 of the
    largest."""
    d = np.sqrt(np.diag(G))
    Gs = G / np.outer(d, d)
    w, v = np.linalg.eigh(Gs)
    keep = w > 1e-13 * w.max()
    return (v[:, keep] @ ((v[:, keep].T @ (b / d)) / w[keep])) / d


def blackman_harris(n):
    k = np.arange(n) / (n - 1)
    a = (0.35875, 0.48829, 0.14128, 0.01168)
    return a[0] - a[1] * np.cos(2 * np.pi * k) + a[2] * np.cos(4 * np.pi * k) - a[3] * np.cos(6 * np.pi * k)


class Fitter:
    def __init__(self, t, y, poly_deg, dic, max_cols, unit_scale=1.0):
        self.t, self.y, self.dic = t, y, dic
        self.n = len(t)
        self.h = t[1] - t[0]
        self.win = blackman_harris(self.n)
        self.wsum = self.win.sum()
        self.A = np.empty((self.n, max_cols), order="F")  # column slices contiguous
        self.cols = []  # (key, power, kind 's'/'c', argpoly)
        self.args = {}  # key -> (argpoly, max power present)
        self.ncols = 0
        for k in range(poly_deg + 1):
            self._add_col(t ** k, ("poly", k, "", None))
        self.G = None
        self.unit_scale = unit_scale
        self.lstsq = LSTSQ

    def _add_col(self, v, meta):
        self.A[:, self.ncols] = v
        self.cols.append(meta)
        self.ncols += 1

    def add_arg(self, key, argpoly, power):
        theta = polyval(argpoly, self.t)
        tp = self.t ** power
        self._add_col(np.sin(theta) * tp, (key, power, "s", argpoly))
        self._add_col(np.cos(theta) * tp, (key, power, "c", argpoly))
        self.args[key] = (argpoly, power)

    def solve(self):
        A = self.A[:, :self.ncols]
        if self.lstsq:
            # QR on the scaled design matrix: conditioning of A, not of A^T A
            d = np.sqrt((A * A).sum(0))
            c = scipy.linalg.lstsq(A / d, self.y, cond=1e-13, lapack_driver="gelsy",
                                   check_finite=False)[0] / d
            self.coef = c
            self.res = self.y - A @ c
            return self.res
        n0 = 0 if self.G is None else self.G.shape[0]
        if n0 < self.ncols:
            new = A[:, n0:]
            G = np.empty((self.ncols, self.ncols))
            if n0:
                G[:n0, :n0] = self.G
                cross = A[:, :n0].T @ new
                G[:n0, n0:] = cross
                G[n0:, :n0] = cross.T
                self.b = np.concatenate([self.b, new.T @ self.y])
            else:
                self.b = new.T @ self.y
            G[n0:, n0:] = new.T @ new
            self.G = G
        c = solve_normal(self.G, self.b)
        self.coef = c
        self.res = self.y - A @ c
        return self.res

    def keep(self, idx):
        """Keep only columns idx (sorted) and refit."""
        idx = np.asarray(idx)
        self.A[:, :len(idx)] = self.A[:, idx]
        if self.G is not None:
            self.G = self.G[np.ix_(idx, idx)]
            self.b = self.b[idx]
        self.cols = [self.cols[i] for i in idx]
        self.ncols = len(idx)
        self.args = {}
        for key, power, _, ap in self.cols:
            if key != "poly":
                self.args[key] = (ap, max(power, self.args.get(key, (None, -1))[1]))
        return self.solve()

    def energy(self, theta, power):
        """Windowed residual energy explained by T^power (sin, cos) of theta."""
        wt = self.win * self.t ** power if power else self.win
        z = (self.res * wt) @ np.exp(-1j * theta)
        return abs(z) ** 2 / (wt * self.t ** power).sum() if power else abs(z) ** 2 / self.wsum

    def peaks(self, pad, sep_bins, max_peaks, frac, min_amp):
        x = np.fft.rfft(self.res * self.win, n=pad * self.n)
        amp = 2 * np.abs(x) / self.wsum
        loc = np.flatnonzero((amp[1:-1] > amp[:-2]) & (amp[1:-1] >= amp[2:])) + 1
        loc = loc[loc > LOW_BINS * pad]  # below this: polynomial territory
        loc = loc[np.argsort(-amp[loc])]
        top = amp[loc[0]] if len(loc) else 0.0
        picked = []
        for k in loc:
            if amp[k] < max(min_amp, frac * top) or len(picked) >= max_peaks:
                break
            if all(abs(k - p) >= sep_bins * pad for p in picked):
                picked.append(k)
        out = []
        for k in picked:
            # parabolic interpolation on log amplitude
            y0, y1, y2 = np.log(amp[k - 1: k + 2])
            dk = 0.5 * (y0 - y2) / (y0 - 2 * y1 + y2)
            w = 2 * np.pi * (k + dk) / (pad * self.n * self.h)
            out.append((w, amp[k]))
        return out


def fit_coordinate(t, y, body, name, target, poly_deg, max_terms, pmax, log, min_amp):
    dic = DICTS[body]
    max_cols = poly_deg + 1 + 2 * max_terms + 64
    fit = Fitter(t, y, poly_deg, dic, max_cols)
    bin_w = 2 * np.pi / (len(t) * (t[1] - t[0]))
    tol = 0.25 * bin_w
    res = fit.solve()
    it = 0
    while True:
        it += 1
        worst = np.abs(res).max()
        nterms = (fit.ncols - poly_deg - 1) // 2
        yr = 2000.0 + 100.0 * t[np.argmax(np.abs(res))]
        log(f"  {name} iter {it}: terms {nterms} max {worst:.4f} (at {yr:.1f}) rms {np.sqrt((res**2).mean()):.4f}")
        if worst <= target or nterms >= max_terms:
            break
        pk = fit.peaks(pad=8, sep_bins=6, max_peaks=60, frac=0.02, min_amp=min_amp)
        if not pk:
            break
        added = set()
        for w, _ in pk:
            # Candidates: (complexity, key, argpoly, power). Poisson powers of
            # arguments already in the basis come first (a T^p residual shows
            # up as humps about 2 bins either side of its argument).
            cands = []
            for k2, (ap2, p2) in fit.args.items():
                # no Poisson powers on periods over a third of the span: they
                # are polynomials in disguise and ruin the conditioning
                if abs(ap2[1] - w) < 3.0 * bin_w and p2 < pmax and ap2[1] > 3.0 * bin_w:
                    cands.append((0, k2, ap2, p2 + 1))
            for i in dic.candidates(w, tol):
                k2 = ("m",) + tuple(int(v) for v in dic.m[i])
                if k2 not in fit.args:
                    cands.append((int(dic.cx[i]), k2, dic.arg_poly(dic.m[i]), 0))
            if not any(k2[0] == "f" and abs(ap2[1] - w) < 0.5 * bin_w for k2, (ap2, _) in fit.args.items()):
                cands.append((10 ** 6, ("f", round(w, 6)), np.array([0.0, w, 0.0, 0.0]), 0))
            if not cands:
                continue
            energy = [fit.energy(polyval(c[2], t), c[3]) for c in cands]
            emax = max(energy)
            ok = [(c, e) for c, e in zip(cands, energy) if e >= IDENT_POWER ** 2 * emax]
            (cx, key, apx, power), _ = min(ok, key=lambda ce: (ce[0][0], -ce[1]))
            if key in added or fit.ncols + 2 > max_cols:
                continue
            fit.add_arg(key, apx, power)
            added.add(key)
        if not added:
            break
        res = fit.solve()
    return fit


def rebuild_columns(fit):
    """Recompute every term column from its argument polynomial, then refit."""
    for j, (key, power, kind, ap) in enumerate(fit.cols):
        if key == "poly":
            continue
        ap = fit.args[key][0]
        theta = polyval(ap, fit.t)
        fit.A[:, j] = (np.sin(theta) if kind == "s" else np.cos(theta)) * fit.t ** power
        fit.cols[j] = (key, power, kind, ap)
    fit.G = None
    return fit.solve()


def refine_free(fit, log, name, iters=3):
    """Gauss-Newton on the free frequencies, jointly with all amplitudes
    (variable projection): d model / d omega_k = sum_p T^(p+1) (a cos - b sin)."""
    bin_w = 2 * np.pi / (fit.n * fit.h)
    for it in range(iters):
        # frequencies under 2 bins trade off against the polynomial: left alone
        free = sorted(k for k in fit.args if k[0] == "f" and fit.args[k][0][1] > 2 * bin_w)
        if not free:
            return
        rms_before = np.sqrt((fit.res ** 2).mean())
        saved = {k: fit.args[k] for k in free}
        jac = np.zeros((fit.n, len(free)), order="F")
        index = {k: i for i, k in enumerate(free)}
        for j, (key, power, kind, ap) in enumerate(fit.cols):
            if key in index:
                theta = polyval(fit.args[key][0], fit.t)
                c = fit.coef[j]
                d = (np.cos(theta) if kind == "s" else -np.sin(theta)) * fit.t ** (power + 1)
                jac[:, index[key]] += c * d
        A = fit.A[:, :fit.ncols]
        n0 = fit.ncols
        G = np.empty((n0 + len(free),) * 2)
        G[:n0, :n0] = fit.G
        cross = A.T @ jac
        G[:n0, n0:] = cross
        G[n0:, :n0] = cross.T
        G[n0:, n0:] = jac.T @ jac
        b = np.concatenate([fit.b, jac.T @ fit.y])
        x = solve_normal(G, b)
        dw = np.clip(x[n0:], -0.2 * bin_w, 0.2 * bin_w)
        for k, i in index.items():
            ap, p = fit.args[k]
            ap = np.array(ap, dtype=float)
            ap[1] += dw[i]
            fit.args[k] = (ap, p)
        res = rebuild_columns(fit)
        rms = np.sqrt((res ** 2).mean())
        log(f"  {name} refine {it + 1}: {len(free)} free, max |d omega| {np.abs(dw).max() / bin_w:.4f} bin, "
            f"max {np.abs(res).max():.4f}, rms {rms:.4f}")
        if rms > rms_before:
            fit.args.update(saved)
            res = rebuild_columns(fit)
            log(f"  {name} refine {it + 1}: rms rose, step reverted (rms {np.sqrt((res ** 2).mean()):.4f})")
            return


def prune(fit, core, target, edge_target, log, name):
    """Drop the smallest terms while the residual stays under `target` on the
    `core` samples and under `edge_target` everywhere, then refit. Two passes."""
    for _ in range(2):
        groups = {}
        for j, (key, power, _, _) in enumerate(fit.cols):
            if key != "poly":
                groups.setdefault((key, power), []).append(j)
        tmax = np.abs(fit.t).max()
        contrib, importance = {}, []
        for g, js in groups.items():
            c = fit.A[:, js] @ fit.coef[js]
            contrib[g] = c
            importance.append((math.hypot(*fit.coef[js]) * tmax ** g[1], g))
        importance.sort(key=lambda x: x[0])
        acc = fit.res.copy()
        removed = set()
        for _, g in importance:
            trial = acc + contrib[g]
            if np.abs(trial[core]).max() <= target and np.abs(trial).max() <= edge_target:
                acc = trial
                removed.add(g)
        # a Poisson power cannot stay without its lower powers
        changed = True
        while changed:
            changed = False
            for (key, power) in list(groups):
                if (key, power) not in removed and power > 0 and (key, power - 1) in removed:
                    removed.discard((key, power - 1))
                    changed = True
        drop = {j for g in removed for j in groups[g]}
        before = len(groups)
        res = fit.keep([j for j in range(fit.ncols) if j not in drop])
        log(f"  {name} prune: {before} -> {before - len(removed)} terms, core max {np.abs(res[core]).max():.4f}, "
            f"full max {np.abs(res).max():.4f}, rms {np.sqrt((res ** 2).mean()):.4f}")
    return fit


def terms_from_fit(fit):
    """Poly coefficients and per-power term lists [A, p0, p1, p2, p3]."""
    poly, by_key = [], {}
    for meta, c in zip(fit.cols, fit.coef):
        key, power, kind, ap = meta
        if key == "poly":
            poly.append(c)
            continue
        e = by_key.setdefault((key, power), {"ap": ap})
        e[kind] = c
    series = {}
    for (key, power), e in by_key.items():
        a, b = e["s"], e["c"]  # a sin + b cos = A sin(theta + phi)
        amp, phi = math.hypot(a, b), math.atan2(b, a)
        ap = np.array(e["ap"], dtype=float)
        row = [amp, ap[0] + phi, ap[1], ap[2], ap[3]]
        series.setdefault(power, []).append((row, key))
    for p in series:
        series[p].sort(key=lambda rk: -rk[0][0])
    return poly, series


def eval_series(poly, series, t):
    y = polyval(poly, t)
    for p, rows in series.items():
        s = np.zeros_like(t)
        for row, _ in rows:
            s += row[0] * np.sin(polyval(row[1:], t))
        y += s * t ** p
    return y


def rate_series(poly, series, t, n_rate):
    """d/dT using all poly terms and the first n_rate T^0 terms (as in Rust)."""
    dp = [k * c for k, c in enumerate(poly)][1:]
    y = polyval(dp, t)
    for row, _ in series.get(0, [])[:n_rate]:
        a, p0, p1, p2, p3 = row
        y += a * (p1 + 2 * p2 * t + 3 * p3 * t * t) * np.cos(p0 + p1 * t + p2 * t * t + p3 * t ** 3)
    return y


def sph_to_icrs(lam, beta, r):
    lam, beta = lam * AS, beta * AS
    x = r * np.cos(beta) * np.cos(lam)
    y = r * np.cos(beta) * np.sin(lam)
    z = r * np.sin(beta)
    c, s = math.cos(EPS0), math.sin(EPS0)
    return np.stack([x, c * y - s * z, s * y + c * z], -1)


def angle_err(a, b):
    na, nb = np.linalg.norm(a, axis=1), np.linalg.norm(b, axis=1)
    return np.arctan2(np.linalg.norm(np.cross(a, b), axis=1), (a * b).sum(1)) / AS, np.abs(na - nb)


DICTS = {}
LSTSQ = False  # set by --lstsq
LOW_BINS = 0.6  # lowest free frequency, in resolution bins (2 pi / span)
IDENT_POWER = 0.95


def fmt(x):
    s = repr(float(x))
    return s if ("e" in s or "." in s) else s + ".0"


def write_rust(models, meta, check=False):
    lines = [
        "// Generated by layers/celestial/tools/fit_de440.py. Do not edit.",
        "//! Sun and Moon series fitted to JPL DE440 (public domain), celestial-0009.",
        f"//! Fit span {meta['span']}, sample step {meta['step_days']} d; de440.bsp sha256 {meta['sha256'][:16]}...",
        "//! Coordinates: geocentric, fixed J2000 ecliptic frame (ICRS rotated by",
        "//! 84,381.406 arcsec about x). Series of lambda, beta in arcsec (their POLY",
        "//! in rad), r in km. y = POLY(T) + T0(T) + T T1(T) + T^2 T2(T); each term is",
        "//! [A, p0, p1, p2, p3]: A sin(p0 + p1 T + p2 T^2 + p3 T^3), T in Julian",
        "//! centuries TDB from J2000.",
        "",
        "pub(crate) type Term = [f64; 5];",
        "",
        "/// Validity of every series: the fit span (Julian dates TT/TDB). Outside it",
        "/// the error grows to arcseconds within decades.",
        f"pub(crate) const VALID_JD: [f64; 2] = [{fmt(meta['valid_jd'][0])}, {fmt(meta['valid_jd'][1])}];",
        "",
    ]
    total = 0
    for body in ("moon", "sun"):
        for coord in ("lon", "lat", "dist"):
            poly, series, n_rate = models[(body, coord)]
            nm = f"{body.upper()}_{coord.upper()}"
            scale = AS if coord in ("lon", "lat") else 1.0
            pc = [c * scale for c in poly]
            lines.append(f"pub(crate) const {nm}_POLY: [f64; {len(pc)}] = [{', '.join(fmt(c) for c in pc)}];")
            for p in range(3):
                rows = series.get(p, [])
                total += len(rows)
                lines.append(f"pub(crate) static {nm}_T{p}: [Term; {len(rows)}] = [")
                for row, _ in rows:
                    lines.append("    [" + ", ".join(fmt(x) for x in row) + "],")
                lines.append("];")
            lines.append(f"pub(crate) const {nm}_RATE_TERMS: usize = {n_rate};")
            lines.append("")
    text = "\n".join(lines)
    if check:
        with open(OUT) as f:
            same = f.read() == text
        if not same:
            sys.exit(f"MISMATCH: regenerated table differs from {os.path.normpath(OUT)}")
        return total
    with open(OUT, "w") as f:
        f.write(text)
    return total


def samples(body, span, step):
    y0, y1 = (float(v) for v in span.split(","))
    jd0, jd1 = J2000 + (y0 - 2000.0) * 365.25, J2000 + (y1 - 2000.0) * 365.25
    jd = np.arange(jd0, jd1, step)
    os.makedirs(CACHE, exist_ok=True)
    cache = os.path.join(CACHE, f"{body}_{jd0:.2f}_{jd1:.2f}_{step}.npy")
    if os.path.exists(cache):
        xyz = np.load(cache)
    else:
        xyz = positions(body, jd)
        np.save(cache, xyz)
    return (jd - J2000) / 36525.0, xyz


def cmd_fit(args, log):
    """Fit one coordinate of one body; save the model to the cache."""
    global LSTSQ
    body, coord = args.body, args.coord
    LSTSQ = args.lstsq
    DICTS[body] = Dictionary(body)
    step = args.step or STEP[body]
    t, xyz = samples(body, args.span, step)
    y = dict(zip(("lon", "lat", "dist"), to_spherical(xyz)))[coord]
    deg = POLY_DEG[coord]
    log(f"{body} {coord}: {len(t)} samples, step {step} d, target {args.target}")
    if args.from_tag:
        # rebuild the basis of an earlier fit (argument phases do not matter:
        # each argument enters as a sin and cos pair)
        with open(os.path.join(CACHE, args.from_tag, f"{body}_{coord}.pkl"), "rb") as f:
            old = pickle.load(f)
        basis = [(p, key, np.array(row[1:])) for p, rows in old["series"].items() for row, key in rows]
        fit = Fitter(t, y, deg, DICTS[body], deg + 1 + 2 * len(basis))
        for p, key, ap in sorted(basis, key=lambda b: b[0]):
            fit.add_arg(key, ap, p)
        res = fit.solve()
        log(f"{body} {coord}: rebuilt {len(basis)} terms from {args.from_tag}: max {np.abs(res).max():.4f}")
    else:
        fit = fit_coordinate(t, y, body, f"{body} {coord}", args.target, deg, args.max_terms,
                             args.pmax, log, 0.05 * args.target)
    if args.refine:
        refine_free(fit, log, f"{body} {coord}", args.refine)
    if args.prune:
        years = 2000.0 + 100.0 * t
        core = (years >= args.core[0]) & (years <= args.core[1])
        prune(fit, core, args.prune, args.prune_edge * args.prune, log, f"{body} {coord}")
    poly, series = terms_from_fit(fit)
    # rate terms: enough T0 terms that the omitted rate amplitude is under 0.3%
    rate_amp = np.array([abs(row[0] * row[2]) for row, _ in series.get(0, [])])
    n_rate = int(np.searchsorted(np.cumsum(rate_amp), (1 - 0.003) * rate_amp.sum()) + 1) if len(rate_amp) else 0
    n_rate = min(n_rate, len(rate_amp))
    res = fit.res
    summary = {"body": body, "coord": coord, "span": args.span, "step_days": step, "target": args.target,
               "refine": args.refine, "prune": args.prune, "prune_core": args.core, "prune_edge": args.prune_edge,
               "terms": sum(len(v) for v in series.values()),
               "free": sum(1 for v in series.values() for _, k in v if k[0] == "f"),
               "by_power": {p: len(v) for p, v in sorted(series.items())},
               "fit_max": round(float(np.abs(res).max()), 5),
               "fit_rms": round(float(np.sqrt((res ** 2).mean())), 5), "rate_terms": n_rate}
    out = os.path.join(CACHE, args.tag)
    os.makedirs(out, exist_ok=True)
    with open(os.path.join(out, f"{body}_{coord}.pkl"), "wb") as f:
        pickle.dump({"poly": poly, "series": series, "n_rate": n_rate, "summary": summary}, f)
    print(json.dumps(summary))


def load_models(tag):
    models = {}
    for body in ("moon", "sun"):
        for coord in ("lon", "lat", "dist"):
            path = os.path.join(CACHE, tag, f"{body}_{coord}.pkl")
            if os.path.exists(path):
                with open(path, "rb") as f:
                    models[(body, coord)] = pickle.load(f)
    return models


def check(models, body, jd):
    tt = (jd - J2000) / 36525.0
    ref = positions(body, jd)
    sph = [eval_series(models[(body, c)]["poly"], models[(body, c)]["series"], tt)
           for c in ("lon", "lat", "dist")]
    return angle_err(sph_to_icrs(*sph), ref)


def cmd_check(args, log):
    """Position error of the saved models against DE440, inside and outside the fit span."""
    models = load_models(args.tag)
    rng = np.random.default_rng(20261211)
    out = {"tag": args.tag}
    for body in ("moon", "sun"):
        if not all((body, c) in models for c in ("lon", "lat", "dist")):
            continue
        rows = {}
        for name, (y0, y1, n) in {"1900-2100": (1900, 2100, 6000), "1850-2150": (1850, 2150, 6000)}.items():
            jd = np.sort(rng.uniform(J2000 + (y0 - 2000) * 365.25, J2000 + (y1 - 2000) * 365.25, n))
            da, dr = check(models, body, jd)
            rows[name] = {"angle_max": round(float(da.max()), 4), "angle_rms": round(float(np.sqrt((da ** 2).mean())), 4),
                          "dist_max_km": round(float(dr.max()), 4)}
        # by 50-year bins over the whole DE440 span (1550 to 2650)
        bins = {}
        for y0 in range(1550, 2650, 50):
            jd = np.sort(rng.uniform(J2000 + (y0 - 2000) * 365.25, J2000 + (y0 + 50 - 2000) * 365.25, 600))
            da, dr = check(models, body, jd)
            bins[f"{y0}"] = [round(float(da.max()), 3), round(float(dr.max()), 3)]
        rows["by_50yr_angle_max_dist_max_km"] = bins
        # beyond DE440: Horizons (DE441) geometric geocentric vectors, if fetched
        naif = {"moon": 301, "sun": 10}[body]
        for side, label in (("lo", "1400-1550"), ("hi", "2650-2800")):
            path = os.path.join(HORIZONS_OUTSIDE, f"vec_{naif}_{side}.txt")
            if not os.path.exists(path):
                continue
            text = open(path).read()
            body_rows = text[text.index("$$SOE") + 5:text.index("$$EOE")].strip().splitlines()
            vals = np.array([[float(r.split(",")[k]) for k in (0, 2, 3, 4)] for r in body_rows])
            tt = (vals[:, 0] - J2000) / 36525.0
            sph = [eval_series(models[(body, c)]["poly"], models[(body, c)]["series"], tt)
                   for c in ("lon", "lat", "dist")]
            da, dr = angle_err(sph_to_icrs(*sph), vals[:, 1:])
            per = {}
            for y0 in range(int(label[:4]), int(label[5:]), 50):
                m = (2000 + 100 * tt >= y0) & (2000 + 100 * tt < y0 + 50)
                per[str(y0)] = [round(float(da[m].max()), 3), round(float(dr[m].max()), 3)]
            rows[f"de441_horizons_{label}_angle_max_dist_max_km"] = per
        out[body] = rows
        log(json.dumps({body: rows}))
    print(json.dumps(out))


def cmd_write(args, log):
    models = load_models(args.tag)
    if len(models) != 6:
        sys.exit(f"need 6 fitted coordinates in {args.tag}, have {sorted(models)}")
    digest = check_manifest()
    spans = {m["summary"]["span"] for m in models.values()}
    steps = sorted({(k[0], m["summary"]["step_days"]) for k, m in models.items()})
    # common span of the six fits, in Julian dates (same year convention as `samples`)
    y0 = max(float(sp.split(",")[0]) for sp in spans)
    y1 = min(float(sp.split(",")[1]) for sp in spans)
    valid_jd = [J2000 + (y0 - 2000.0) * 365.25, J2000 + (y1 - 2000.0) * 365.25]
    meta = {"span": ", ".join(sorted(spans)), "step_days": ", ".join(f"{b} {s}" for b, s in steps), "sha256": digest,
            "valid_jd": valid_jd}
    conv = {k: (m["poly"], m["series"], m["n_rate"]) for k, m in models.items()}
    n = write_rust(conv, meta, check=args.check)
    print(json.dumps({"matches" if args.check else "wrote": os.path.normpath(OUT), "terms": n,
                      "per_coordinate": {f"{k[0]}_{k[1]}": m["summary"] for k, m in models.items()}}))


STEP = {"moon": 1.25, "sun": 2.0}
POLY_DEG = {"lon": 4, "lat": 2, "dist": 2}


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    f = sub.add_parser("fit")
    f.add_argument("--body", required=True, choices=["moon", "sun"])
    f.add_argument("--coord", required=True, choices=["lon", "lat", "dist"])
    f.add_argument("--target", type=float, required=True, help="residual max: arcsec (lon, lat) or km (dist)")
    f.add_argument("--span", default="1849.99,2150.0", help="fit span, years")
    f.add_argument("--step", type=float, default=0.0, help="sample step in days (0: per body default)")
    f.add_argument("--max-terms", type=int, default=900)
    f.add_argument("--pmax", type=int, default=2)
    f.add_argument("--prune", type=float, default=0.0, help="after fitting, drop terms while max on core <= this")
    f.add_argument("--core", type=lambda v: [float(x) for x in v.split(",")], default=[1900.0, 2100.0])
    f.add_argument("--prune-edge", type=float, default=3.0, help="full-span bound, multiple of --prune")
    f.add_argument("--lstsq", action="store_true", help="solve by QR on the design matrix (long spans)")
    f.add_argument("--refine", type=int, default=0, help="Gauss-Newton iterations on free frequencies")
    f.add_argument("--from-tag", default="", help="reuse the unpruned fit saved under this tag")
    for name in ("check", "write"):
        sub.add_parser(name)
    sub.choices["write"].add_argument("--check", action="store_true",
                                      help="compare with the committed file instead of writing; exit 1 on mismatch")
    for p in sub.choices.values():
        p.add_argument("--tag", default="main", help="model directory under the cache")
    args = ap.parse_args()
    log = lambda s: print(s, file=sys.stderr, flush=True)  # noqa: E731
    check_manifest()
    {"fit": cmd_fit, "check": cmd_check, "write": cmd_write}[args.cmd](args, log)


if __name__ == "__main__":
    main()
