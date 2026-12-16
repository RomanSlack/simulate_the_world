"""Lake inherent optical properties (IOPs) and the forward Rrs model (task water-lakes-0004).

Reuses the ocean layer's reference bio-optics (layers/ocean/tools/bio_optics.py, read only):
pure water absorption (Pope and Fry 1997), phytoplankton absorption (Bricaud et al. 1998),
Case-1 particle backscatter (Morel and Maritorena 2001) and the Gordon et al. 1988 rrs(u).
Lake-specific additions, each with its source in `iop_sets.json`:

  brine water backscatter  bb_w(S) = bb_pw (1 + 0.30 S / 37), bb_pw = Morel 1974 seawater / 1.30.
                           Morel 1974: b_sw = 1.30 b_pw at S 35 to 39. Linear in S is the
                           leading-order concentration-fluctuation term of Zhang et al. 2009
                           (Opt. Express 17, 5698); extrapolating it from 40 to 150 g/kg is
                           UNVERIFIED (plan: evaluate Zhang's full model with NaCl-brine
                           compressibility and activity data).
  salt in absorption       neglected: Pegau et al. 1997 (Appl. Opt. 36) and Sullivan et al. 2006
                           (Appl. Opt. 45) give salinity coefficients of order 1e-5 /m per PSU
                           below 700 nm, about 0.002 /m at 150 g/kg against a_w(655) = 0.35 /m.
  CDOM                     a_g(l) = a_g(440) exp(-S_g (l - 440)), S_g = 0.014 /nm (Bricaud,
                           Morel and Prieur 1981, L&O 26).
  minerals (non-algal)     Babin et al. 2003 (JGR 108, C7): a*_nap(443) = 0.041 m^2/g,
                           slope 0.0123 /nm; b*_p(555) about 0.5 m^2/g. Backscatter ratio
                           0.0183 (Petzold average particle phase function, Mobley 1994) gives
                           bb*_min(555) = 0.0093 m^2/g; spectral shape (555/l)^1 (UNVERIFIED).
  above-surface Rrs        Rrs = 0.52 (1.34 / n)^2 rrs / (1 - 1.7 rrs): Lee et al. 2002 with the
                           n^2 radiance law for the brine index (n = 1.361 at 15%: factor 0.969).
                           UNVERIFIED against full radiative transfer (plan: OSOAA with
                           SEA.Ind 1.361, ocean-0006's build).
  band Rrs                 Rrs weighted by the Landsat 8 OLI relative spectral response
                           ($STW_DATA/refs/lakes/oli_rsr_b234.csv, NASA/USGS prelaunch RSR as
                           resampled to 2.5 nm in Py6S 1.9.2); flat irradiance weighting
                           (the solar spectrum varies under 10% inside a band).
  Secchi depth             Lee et al. 2015 (RSE 169): Z_SD = 1 / (2.5 Kd_tr) ln(|0.14 - Rrs_tr| / 0.013),
                           Kd from Lee et al. 2005 (JGR 110): Kd = (1 + 0.005 theta_s) a
                           + 4.18 (1 - 0.52 exp(-10.8 a)) bb, tr = band of minimum Kd.
"""

import importlib.util
import json
import os

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", "..", ".."))
DATA = os.environ.get("STW_DATA", "/data/stw")

_spec = importlib.util.spec_from_file_location("bio_optics", os.path.join(REPO, "layers", "ocean", "tools", "bio_optics.py"))
bio = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(bio)

WL = np.arange(400.0, 720.0 + 1e-9, 2.5)
G0, G1 = bio.G_COEF["gordon88"]
S_G = 0.014
A_NAP_443 = 0.041
S_NAP = 0.0123
BB_MIN_555 = 0.51 * 0.0183


def load_sets():
    return json.load(open(os.path.join(HERE, "..", "iop_sets.json")))


def bb_water(wl, salinity_g_per_kg):
    return bio.bb_w(wl) / 1.30 * (1.0 + 0.30 * salinity_g_per_kg / 37.0)


def iops(wl, p):
    """Absorption and backscatter (1/m) for parameter dict p:
    chl (mg/m^3), a_g440 (1/m), c_min (g/m^3), salinity_g_per_kg."""
    chl = max(p["chl"], 1e-3)
    a = (bio.a_w(wl) + bio.a_ph(wl, chl) + p["a_g440"] * np.exp(-S_G * (wl - 440.0))
         + p["c_min"] * p.get("a_nap443_per_g", A_NAP_443) * np.exp(-S_NAP * (wl - 443.0)))
    bb = (bb_water(wl, p["salinity_g_per_kg"]) + bio.bb_p(wl, chl) + p["c_min"] * BB_MIN_555 * (555.0 / wl)
          + p.get("bbp_chl555", 0.0) * chl * (555.0 / wl))
    return a, bb


def rrs(wl, p):
    a, bb = iops(wl, p)
    u = bb / (a + bb)
    r = G0 * u + G1 * u * u
    return 0.52 * (1.34 / p["n_water"]) ** 2 * r / (1.0 - 1.7 * r)


_RSR = None


def oli_rsr():
    global _RSR
    if _RSR is None:
        path = os.path.join(DATA, "refs", "lakes", "oli_rsr_b234.csv")
        rows = np.genfromtxt(path, delimiter=",", names=True)
        _RSR = {f"B{int(b)}": (rows["wavelength_nm"][rows["band"] == b], rows["rsr"][rows["band"] == b])
                for b in (2, 3, 4)}
    return _RSR


def band_rrs(p):
    out = {}
    for b, (wl, r) in oli_rsr().items():
        out[b] = float(np.sum(rrs(wl, p) * r) / np.sum(r))
    return out


def secchi_m(p, sun_zenith_deg=30.0):
    a, bb = iops(WL, p)
    kd = (1.0 + 0.005 * sun_zenith_deg) * a + 4.18 * (1.0 - 0.52 * np.exp(-10.8 * a)) * bb
    i = int(np.argmin(np.where((WL >= 443) & (WL <= 665), kd, np.inf)))
    rt = rrs(WL[i:i + 1], p)[0]
    return float(1.0 / (2.5 * kd[i]) * np.log(abs(0.14 - rt) / 0.013))


def params(set_entry, **override):
    p = {k: set_entry[k]["value"] if isinstance(set_entry[k], dict) else set_entry[k]
         for k in ("chl", "a_g440", "c_min", "salinity_g_per_kg", "n_water")}
    for k in ("a_nap443_per_g", "bbp_chl555"):
        if k in set_entry:
            p[k] = set_entry[k]["value"]
    p.update(override)
    return p
