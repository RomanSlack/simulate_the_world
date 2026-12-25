#!/usr/bin/env python3
"""Spectral clear-sky reference, single process (scout-skylight, 2026-12-24). Evaluation only.

Backward Monte Carlo in a spherical shell atmosphere, 41 wavelengths (380 to 780 nm every
10 nm) per path. It answers what the DISORT tables cannot: sun at or below the horizon,
cameras above the valley floor, and the light scattered into a path of finite length
(aerial perspective). It shares only the optical properties with libRadtran (Rayleigh,
ozone and OPAC layers as uvspec prints them); the transport is this file's own, so an
agreement with the libRadtran tables checks both.

- First scattering: quadrature along the view ray (no noise). Orders 2 and up: Monte Carlo
  with forced collisions and a sun connection at every vertex. All wavelengths share one
  path; five hero wavelengths and the balance heuristic (Wilkie et al. 2014) keep the
  weights bounded.
- Media: Rayleigh (with depolarisation 0.0279), ozone + NO2 absorption, and three OPAC
  continental-clean layers (0-2, 2-12, 12-35 km), each with its own Mie phase function.
- Scalar (no polarisation) and no refraction: sun elevations are geometric.

    from sky_mc import Atmosphere, sky, path
    atm = Atmosphere(ground_km=1.3, aod550=0.050, albedo=0.10)
"""
import json
import math
import os
import sys
import tempfile
from pathlib import Path

import numba as nb
import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import libradtran_ref as lr  # noqa: E402
import opac_phase as op  # noqa: E402

WORK = Path(os.environ.get("STW_DATA", "/data/stw")) / "derived/atmosphere/skylight"
WL = np.arange(380, 781, 10).astype(float)
HERO = np.array([2, 7, 13, 20, 27])  # 400, 450, 510, 580, 650 nm
NTH = 721
TH = np.pi * (np.arange(NTH) / (NTH - 1)) ** 2  # dense in the aureole
R_SITE = 6370.0  # km at sea level
DEPOL = 0.0279
GG = 0.75  # asymmetry of the twilight guide lobe


def optical_layers(ground_km):
    """uvspec's own layer optics at every wavelength, OPAC scaled to AOD 0.082 at 550 nm (cached)."""
    f = WORK / f"layers_{ground_km:.3f}.json"
    if f.exists():
        return json.loads(f.read_text())
    import derive_params as dp
    lr.WORK = WORK / f"lrt_{ground_km:.3f}"
    lr.SITE_ALT_KM, lr.AOD550 = ground_km, 0.082
    lr.prep()
    tabs = [dp.layer_table(w) for w in WL]
    out = {"z_km": [r["z_km"] - ground_km for r in tabs[0]], "dz_km": [r["dz_km"] for r in tabs[0]]}
    for k in ("ray", "aer_sca", "aer_abs", "mol_abs"):
        out[k] = [[r[k] for r in t] for t in tabs]  # [wl][layer], optical depths
    f.write_text(json.dumps(out))
    return out


def opac_type_phase(z_km, ground_km):
    """Mixture phase function (1/sr) on TH for the OPAC layer around height z_km above ground."""
    f = WORK / f"phase_{ground_km:.3f}_{z_km:g}.npy"
    if f.exists():
        return np.load(f)
    prof = np.loadtxt(lr.LRT / "data/aerosol/OPAC/standard_aerosol_files/continental_clean.dat", comments="#")
    prof = prof[np.argsort(prof[:, 0])]
    m = prof[np.searchsorted(prof[:, 0], z_km, side="right") - 1, 1:]
    if z_km > 11.5:
        m = np.array([0, 0, 0, 1e-7])
    zr, rh = op.relative_humidity()
    sps = {s: op.load_species(s) for s in op.SPECIES}
    out = np.empty((len(WL), NTH))
    for i, w in enumerate(WL):
        p = 0.0
        for k, s in enumerate(op.SPECIES):
            ext, ssa, grid, ph = op.species_at(sps[s], w, float(np.interp(z_km + ground_km, zr, rh)))
            p = p + ext * ssa * m[k] * ph
        v = np.exp(np.interp(np.degrees(TH), grid, np.log(p)))
        out[i] = v / (2 * np.pi * np.trapezoid(v * np.sin(TH), TH))
    np.save(f, out)
    return out


class Atmosphere:
    """`aerosol`: None = OPAC continental clean, or a dict from a measurement, one column type:
    aod[wl], ssa[wl], phase[wl][NTH] (put into the 0-2 km layer shape with scale height `h_km`)."""

    def __init__(self, ground_km=1.3, aod550=0.050, albedo=0.10, aerosol=None, ozone_scale=1.0, rayleigh_scale=1.0):
        L = optical_layers(ground_km)
        z, dz = np.array(L["z_km"]), np.array(L["dz_km"])
        edges = [z[0]]
        for a, d in zip(z, dz):
            n = max(1, int(math.ceil(d / (0.1 if a < 2.6 else 0.25 if a < 12 else 0.5 if a < 30 else 5))))
            edges += [a + d * (i + 1) / n for i in range(n)]
        self.edges = np.array(edges)
        zc = 0.5 * (self.edges[1:] + self.edges[:-1])
        src = np.clip(np.searchsorted(z, zc, side="right") - 1, 0, len(z) - 1)
        i550 = int(np.argmin(abs(WL - 550)))
        ray, mol = np.array(L["ray"]), np.array(L["mol_abs"])
        aer = np.array(L["aer_sca"]) + np.array(L["aer_abs"])
        asca = np.array(L["aer_sca"])
        # Rayleigh inside a layer follows the local exponential slope; the layer total is kept.
        rd = ray[i550] / dz
        slope = np.gradient(np.log(rd), z + dz / 2)
        shape = np.exp(slope[src] * (zc - (z + dz / 2)[src]))
        ddz = np.diff(self.edges)
        tot = np.zeros(len(z)); np.add.at(tot, src, shape * ddz)
        dens = np.zeros((5, len(zc)))
        dens[0] = shape * (ray[i550] / tot)[src]
        dens[1] = (mol[i550] / dz)[src]
        # Molecular absorption changes shape with wavelength only through NO2 (< 3% of it).
        s_ext, s_sca = np.zeros((5, len(WL))), np.zeros((5, len(WL)))
        s_ext[0] = ray.sum(1) / ray[i550].sum() * rayleigh_scale
        s_sca[0] = s_ext[0]
        s_ext[1] = mol.sum(1) / mol[i550].sum() * ozone_scale
        self.phase = np.zeros((5, len(WL), NTH))
        g = DEPOL / (2 - DEPOL)
        self.phase[0] = 3 / (16 * np.pi * (1 + 2 * g)) * ((1 + 3 * g) + (1 - g) * np.cos(TH) ** 2)
        if aerosol is None:
            k = aod550 / 0.082
            for t, (lo, hi, zp) in enumerate(((0, 2, 0.5), (2, 12, 5.0), (12, 99, 20.0))):
                sel = (z + dz / 2 >= lo) & (z + dz / 2 < hi)
                ext = np.where(sel, aer[i550] / dz, 0.0)
                w = np.exp(-(zc - (z + dz / 2)[src]) / 8.0) if t < 2 else 1.0  # OPAC: density falls by e in 8 km
                dens[2 + t] = ext[src] * w
                s_ext[2 + t] = k * aer[:, sel].sum(1) / aer[i550, sel].sum()
                s_sca[2 + t] = k * asca[:, sel].sum(1) / aer[i550, sel].sum()
                self.phase[2 + t] = opac_type_phase(zp, ground_km)
        else:
            h = aerosol.get("h_km", 2.0)
            d = np.exp(-zc / h); d /= (d * ddz).sum()
            dens[2] = d
            s_ext[2], s_sca[2], self.phase[2] = aerosol["aod"], aerosol["aod"] * aerosol["ssa"], aerosol["phase"]
            self.phase[3:] = self.phase[2]
        self.dens, self.s_ext, self.s_sca = dens, s_ext, s_sca
        self.r = R_SITE + ground_km + self.edges
        self.albedo = np.broadcast_to(np.asarray(albedo, float), WL.shape).copy()
        self.ground_km = ground_km
        # Scattering-angle CDFs at the hero wavelengths
        self.cdf = np.zeros((5, len(HERO), NTH))
        for t in range(5):
            for j, h in enumerate(HERO):
                p = self.phase[t, h] * np.sin(TH)
                c = np.concatenate([[0], np.cumsum(0.5 * (p[1:] + p[:-1]) * np.diff(TH))])
                self.cdf[t, j] = c / c[-1] if c[-1] > 0 else np.linspace(0, 1, NTH)

    def column(self):
        """Vertical optical depth per species [5][wl]."""
        return self.s_ext * (self.dens * np.diff(self.edges)).sum(1)[:, None]

    def args(self):
        return self.r, self.dens, self.s_ext, self.s_sca, self.phase, self.cdf, self.albedo


@nb.njit(fastmath=True, cache=True)
def trace(r_e, dens, r0, mu, lmax, cols, s_h, tau_stop):
    """March the shells from radius r0 along cosine mu. Adds species columns to `cols`.
    Stops at lmax, the ground, space, or when optical depth `s_h . cols` reaches tau_stop.
    Returns (distance, end: 0 space, 1 ground, 2 lmax, 3 tau_stop)."""
    n = len(r_e) - 1
    cols[:] = 0.0
    i = min(max(np.searchsorted(r_e, r0, side="right") - 1, 0), n - 1)
    if mu < 0 and i > 0 and r0 <= r_e[i]:
        i -= 1
    b, q = r0 * mu, r0 * r0 * (1 - mu * mu)
    t, tau = 0.0, 0.0
    down = mu < 0
    while True:
        if down and q < r_e[i] ** 2:
            t1 = -b - math.sqrt(max(r_e[i] ** 2 - q, 0.0)); nxt = -1
        else:
            down = False
            t1 = -b + math.sqrt(max(r_e[i + 1] ** 2 - q, 0.0)); nxt = 1
        end = -1
        if t1 >= lmax:
            t1 = lmax; end = 2
        ds = max(t1 - t, 0.0)
        if tau_stop < 1e30:
            k = 0.0
            for s in range(5):
                k += s_h[s] * dens[s, i]
            if tau + k * ds >= tau_stop:
                ds = (tau_stop - tau) / k
                for s in range(5):
                    cols[s] += dens[s, i] * ds
                return t + ds, 3
            tau += k * ds
        for s in range(5):
            cols[s] += dens[s, i] * ds
        t = max(t1, t)
        if end == 2:
            return t, 2
        i += nxt
        if i < 0:
            return t, 1
        if i >= n:
            return t, 0


@nb.njit(fastmath=True, cache=True)
def shell(r_e, r):
    return min(max(np.searchsorted(r_e, r, side="right") - 1, 0), len(r_e) - 2)


@nb.njit(fastmath=True, cache=True)
def th_index(c):
    x = math.sqrt(math.acos(min(1.0, max(-1.0, c))) / math.pi) * (NTH - 1)
    i = min(int(x), NTH - 2)
    return i, x - i


@nb.njit(fastmath=True, cache=True)
def single(r_e, dens, s_ext, s_sca, phase, r0, view, sun, lmax, steps):
    """First scattering by quadrature: [Rayleigh, aerosol][wl], and the path transmittance."""
    nl = s_ext.shape[1]
    out = np.zeros((2, nl)); tr = np.zeros(nl)
    cols, cs, one = np.zeros(5), np.zeros(5), np.zeros(5)
    mu = view[2]
    L, end = trace(r_e, dens, r0, mu, lmax, cols, one, 1e31)
    for l in range(nl):
        tr[l] = math.exp(-(s_ext[:, l] * cols).sum())
    ct = view[0] * sun[0] + view[1] * sun[1] + view[2] * sun[2]
    i, f = th_index(ct)
    ph = np.empty((5, nl))
    for s in range(5):
        for l in range(nl):
            ph[s, l] = phase[s, l, i] * (1 - f) + phase[s, l, i + 1] * f
    t0 = 0.0
    for k in range(steps):
        t1 = L * ((k + 1) / steps) ** 2
        t, dt = 0.5 * (t0 + t1), t1 - t0
        t0 = t1
        x, y, z = view[0] * t, view[1] * t, r0 + view[2] * t
        r = math.sqrt(x * x + y * y + z * z)
        _, e = trace(r_e, dens, r, (x * sun[0] + y * sun[1] + z * sun[2]) / r, 1e9, cs, one, 1e31)
        if e == 1:
            continue
        trace(r_e, dens, r0, mu, t, cols, one, 1e31)
        j = shell(r_e, r)
        for l in range(nl):
            tau = 0.0
            for s in range(5):
                tau += s_ext[s, l] * (cols[s] + cs[s])
            w = math.exp(-tau) * dt
            out[0, l] += w * s_sca[0, l] * dens[0, j] * ph[0, l]
            for s in range(2, 5):
                out[1, l] += w * s_sca[s, l] * dens[s, j] * ph[s, l]
    return out, tr


@nb.njit(fastmath=True, cache=True)
def multiple(r_e, dens, s_ext, s_sca, phase, cdf, albedo, hero, r0, view, sun, lmax, n_paths, n_batch, seed, max_order, guide, guide_w):
    """Orders 2 and up (and the ground, any order): [batch][wl]."""
    np.random.seed(seed)
    nl, nh = s_ext.shape[1], len(hero)
    out = np.zeros((n_batch, nl))
    cols, cs, one = np.zeros(5), np.zeros(5), np.zeros(5)
    f, p, ph = np.empty(nl), np.empty(nh), np.empty((5, nl))
    for path in range(n_paths):
        b = path % n_batch
        h = (path // n_batch) % nh  # every batch uses every hero
        sh = s_ext[:, hero[h]].copy()
        px, py, pz = 0.0, 0.0, r0
        dx, dy, dz = view[0], view[1], view[2]
        f[:] = 1.0; p[:] = 1.0
        for order in range(max_order):
            r = math.sqrt(px * px + py * py + pz * pz)
            mu = min(1.0, max(-1.0, (px * dx + py * dy + pz * dz) / r))
            lm = lmax if order == 0 else 1e9
            Lt, end = trace(r_e, dens, r, mu, lm, cols, one, 1e31)
            forced = end != 1
            tt = 0.0
            for s in range(5):
                tt += sh[s] * cols[s]
            u = np.random.random()
            if forced:
                target = -math.log(1 - u * (1 - math.exp(-tt)))
                for j in range(nh):
                    tj = 0.0
                    for s in range(5):
                        tj += s_ext[s, hero[j]] * cols[s]
                    p[j] /= max(1 - math.exp(-tj), 1e-30)
                target = min(target, tt * (1 - 1e-9))
            else:
                target = -math.log(1 - u)
            ground = (not forced) and target >= tt
            if ground:
                t = Lt
            else:
                t, _ = trace(r_e, dens, r, mu, lm, cols, sh, target)
            px += dx * t; py += dy * t; pz += dz * t
            r = math.sqrt(px * px + py * py + pz * pz)
            mus = (px * sun[0] + py * sun[1] + pz * sun[2]) / r
            i = shell(r_e, r)
            for l in range(nl):
                tau = 0.0
                for s in range(5):
                    tau += s_ext[s, l] * cols[s]
                f[l] *= math.exp(-tau)
            for j in range(nh):
                tau, k = 0.0, 0.0
                for s in range(5):
                    tau += s_ext[s, hero[j]] * cols[s]; k += s_ext[s, hero[j]] * dens[s, i]
                p[j] *= math.exp(-tau) * (1.0 if ground else k)
            m = p.sum() / nh
            for l in range(nl):
                f[l] /= m
            p /= m
            if ground:
                r = r_e[0] * (1 + 1e-12)
                nx, ny, nz = px / r, py / r, pz / r
                if mus > 0:
                    trace(r_e, dens, r, mus, 1e9, cs, one, 1e31)
                    for l in range(nl):
                        tau = 0.0
                        for s in range(5):
                            tau += s_ext[s, l] * cs[s]
                        out[b, l] += f[l] * albedo[l] / math.pi * mus * math.exp(-tau)
                for l in range(nl):
                    f[l] *= albedo[l]
                c = math.sqrt(np.random.random())
                ux, uy, uz = nx, ny, nz
            else:
                _, e = trace(r_e, dens, r, mus, 1e9, cs, one, 1e31)
                if order > 0 and e != 1:
                    q, w = th_index(dx * sun[0] + dy * sun[1] + dz * sun[2])
                    for l in range(nl):
                        tau, v = 0.0, 0.0
                        for s in range(5):
                            tau += s_ext[s, l] * cs[s]
                            if s != 1 and dens[s, i] > 0:
                                v += s_sca[s, l] * dens[s, i] * (phase[s, l, q] * (1 - w) + phase[s, l, q + 1] * w)
                        out[b, l] += f[l] * v * math.exp(-tau)
                # Direction: the guide lobe (twilight only), or species then angle at the hero wavelength.
                guided = np.random.random() < guide_w
                if guided:
                    u = np.random.random()
                    c = (1 + GG * GG - ((1 - GG * GG) / (1 - GG + 2 * GG * u)) ** 2) / (2 * GG)
                    ux, uy, uz = guide[0], guide[1], guide[2]
                else:
                    tot = 0.0
                    for s in range(5):
                        tot += s_sca[s, hero[h]] * dens[s, i]
                    u = np.random.random() * tot
                    k = 0
                    for s in range(5):
                        a = s_sca[s, hero[h]] * dens[s, i]
                        if a > 0:
                            k = s
                            if u < a:
                                break
                            u -= a
                    v = np.random.random()
                    q = min(max(np.searchsorted(cdf[k, h], v, side="right") - 1, 0), NTH - 2)
                    g = (v - cdf[k, h, q]) / max(cdf[k, h, q + 1] - cdf[k, h, q], 1e-30)
                    # uniform in cos inside the cell
                    c0, c1 = math.cos(math.pi * (q / (NTH - 1)) ** 2), math.cos(math.pi * ((q + 1) / (NTH - 1)) ** 2)
                    c = c0 + (c1 - c0) * g
                    ux, uy, uz = dx, dy, dz
                ox, oy, oz = dx, dy, dz
            # new direction at polar cosine c around (ux, uy, uz)
            ph1 = 2 * math.pi * np.random.random()
            sth = math.sqrt(max(0.0, 1 - c * c))
            if abs(uz) < 0.9:
                ax, ay, az = -uy, ux, 0.0
            else:
                ax, ay, az = 0.0, -uz, uy
            n = math.sqrt(ax * ax + ay * ay + az * az); ax /= n; ay /= n; az /= n
            bx, by, bz = uy * az - uz * ay, uz * ax - ux * az, ux * ay - uy * ax
            cp, sp = math.cos(ph1) * sth, math.sin(ph1) * sth
            dx, dy, dz = c * ux + cp * ax + sp * bx, c * uy + cp * ay + sp * by, c * uz + cp * az + sp * bz
            n = math.sqrt(dx * dx + dy * dy + dz * dz); dx /= n; dy /= n; dz /= n
            if not ground:
                q, w = th_index(ox * dx + oy * dy + oz * dz)
                for l in range(nl):
                    v = 0.0
                    for s in range(5):
                        if s != 1 and dens[s, i] > 0:
                            v += s_sca[s, l] * dens[s, i] * (phase[s, l, q] * (1 - w) + phase[s, l, q + 1] * w)
                    f[l] *= v
                c = guide[0] * dx + guide[1] * dy + guide[2] * dz
                pg = (1 - GG * GG) / (4 * math.pi * (1 + GG * GG - 2 * GG * c) ** 1.5)
                for j in range(nh):
                    v, a = 0.0, 0.0
                    for s in range(5):
                        if s != 1 and dens[s, i] > 0:
                            v += s_sca[s, hero[j]] * dens[s, i] * (phase[s, hero[j], q] * (1 - w) + phase[s, hero[j], q + 1] * w)
                            a += s_sca[s, hero[j]] * dens[s, i]
                    p[j] *= (1 - guide_w) * v / a + guide_w * pg
            m = p.sum() / nh
            mx = 0.0
            for l in range(nl):
                f[l] /= m
                mx = max(mx, f[l])
            p /= m
            if order > 2 and mx < 0.5:
                if np.random.random() > mx / 0.5:
                    break
                f /= mx / 0.5
    return out * n_batch / n_paths


def direction(zen_deg, raz_deg):
    z, a = math.radians(zen_deg), math.radians(raz_deg)
    return np.array([math.sin(z) * math.cos(a), math.sin(z) * math.sin(a), math.cos(z)])


def path(atm, sun_el, zen, raz, eye_km=0.0017, dist_km=1e9, n=100_000, seed=1, steps=600, max_order=60):
    """Radiance per unit solar irradiance (1/sr) scattered into the view ray over dist_km.
    dict: rayleigh1, aerosol1 (first scattering), multi, total [wl]; se = standard error of
    total; trans = transmittance of the path."""
    r_e, dens, se_, ss, ph, cdf, alb = atm.args()
    r0 = r_e[0] + eye_km
    v, s = direction(zen, raz), direction(90 - sun_el, 0)
    # Twilight: light arrives by way of the sunlit air above the sun's horizon, which plain phase
    # sampling rarely finds. Half the directions go to a lobe there (weights stay unbiased).
    guide, gw = direction(85, 0), 0.5 if sun_el < 3 else 0.0
    one, tr = single(r_e, dens, se_, ss, ph, r0, v, s, dist_km, steps)
    nb_ = 25
    m = multiple(r_e, dens, se_, ss, ph, cdf, alb, HERO, r0, v, s, dist_km, n, nb_, seed, max_order, guide, gw) if n else np.zeros((nb_, len(WL)))
    mm = m.mean(0)
    return {"rayleigh1": one[0], "aerosol1": one[1], "multi": mm, "total": one[0] + one[1] + mm,
            "se": m.std(0, ddof=1) / math.sqrt(nb_), "trans": tr, "batches": m}


_S = {}


def solar():
    if "s" not in _S:
        _S["s"] = np.loadtxt(Path(os.environ.get("STW_DATA", "/data/stw")) / "refs/atmosphere/solar_kurucz_5nm.dat")[:, 1]
    return _S["s"]


def rgb(l_per_e0):
    """L/E0 on WL -> (Y, linear Rec.709) in W m-2 sr-1, as libradtran_ref (Kurucz 5 nm, CIE 1931)."""
    v = np.asarray(l_per_e0)
    s = np.array([np.interp(lr.WL, WL, x) for x in v.reshape(-1, len(WL))]) * solar()
    xyz, c = lr.to_rgb(s)
    return xyz[:, 1].reshape(v.shape[:-1]), c.reshape(v.shape[:-1] + (3,))


def validate(n=100_000):
    """Against libradtran_ref's tables (AOD 0.082, albedo 0.3): DISORT for sun >= 15, MYSTIC below."""
    ref = json.loads((lr.OUT / "sky_dome_slc.json").read_text())
    vz, az = ref["meta"]["vza_deg"], ref["meta"]["raz_deg"]
    atm = Atmosphere(1.3, 0.082, 0.3)
    print("columns at 550:", atm.column()[:, int(np.argmin(abs(WL - 550)))].round(4))
    allr = {}
    for e in (60, 15, 5, 2, -4):
        src = {60: "disort", 15: "disort", 5: "mystic_horizon", 2: "mystic", -4: "mystic"}[e]
        ent = ref["dome"][str(e)][src]
        vzz = ent.get("vza_deg", vz)
        rs = []
        for z in (0.0, 45.0, 75.0, 85.0, 89.5):
            for a in (30.0, 90.0, 180.0):
                if (z == 0 and a != 90) or z not in vzz:
                    continue
                t = ent["rgb"][vzz.index(z)][az.index(a) if z > 0 else 0]
                if t is None or t[0] is None:
                    continue
                q = path(atm, e, z, a, n=n * (4 if e < 5 else 1))
                y, c = rgb(q["total"]); _, cb = rgb(q["batches"])
                yr = float(np.dot([0.2126729, 0.7151522, 0.0721750], t))
                r = c / np.array(t)
                rs.append(y / yr)
                yb = cb @ [0.2126729, 0.7151522, 0.0721750]
                print(f"sun {e:3d} zen {z:4.1f} raz {a:5.1f}  Y mc/{src[:6]} {y / yr:.3f} (+-{yb.std(ddof=1) / 5 / y:.3f})  rgb {r.round(3)}", flush=True)
        allr[e] = (float(np.mean(rs)), float(np.std(rs)))
    print(allr)


if __name__ == "__main__":
    if sys.argv[1:] == ["validate"]:
        validate()
