"""Reference bio-optical model (ocean-0003), f64, spectral.

Chlorophyll (mg m^-3) -> Case-1 inherent optical properties -> remote-sensing
reflectance Rrs (sr^-1), with the Lee et al. (1999) shallow-water bottom term.
This is the offline reference; the engine path is `stw_ocean::bio` (Rust) and
the LUT it bakes for Slang. Tables come from $STW_DATA/raw/ocean (see
layers/ocean/README.md, "Data and licences").

Components (sources):
  a_w   pure water absorption: Pope and Fry 1997 (380 to 727.5 nm, 2.5 nm),
        Smith and Baker 1981 outside that range (10 nm).
  b_w   pure seawater scattering: Morel 1974, b_sw = 0.00288 (lambda/500)^-4.32,
        bb_w = b_sw / 2.
  a_ph  phytoplankton absorption: Bricaud et al. 1998, a_ph = A Chl^E (400 to
        720 nm, 2 nm; held constant outside).
  a_y   CDOM plus detritus: Morel and Maritorena 2001 (after Prieur and
        Sathyendranath 1981): a_y(lambda) = 0.2 [a_w(440) + a_ph(440)]
        exp(-0.014 (lambda - 440)).
        Variant "mg09": Morel and Gentili 2009, a_y(400) = 0.065 Chl^0.63,
        slope 0.018.
  bb_p  particle backscatter: Morel and Maritorena 2001 eq. 13-14,
        bb_p = 0.416 Chl^0.766 [0.002 + 0.01 (0.5 - 0.25 log10 Chl)
        (lambda/550)^nu], nu = 0.5 (log10 Chl - 0.3) for Chl < 2, else 0.
  rrs   subsurface: rrs = g0 u + g1 u^2, u = bb / (a + bb);
        Gordon et al. 1988 (g0 0.0949, g1 0.0794) or Lee et al. 2002
        (g0 0.089, g1 0.125).
  Rrs   above surface: Rrs = 0.52 rrs / (1 - 1.7 rrs) (Lee et al. 2002).
  shallow: Lee et al. 1999 eq. (rrs = rrs_dp [1 - exp(-(1/cos tw + Du_C/cos t) k H)]
        + rho/pi exp(-(1/cos tw + Du_B/cos t) k H)), Du_C = 1.03 (1 + 2.4 u)^0.5,
        Du_B = 1.04 (1 + 5.4 u)^0.5, k = a + bb; rrs_dp is the deep rrs above
        (Lee's own (0.084 + 0.17 u) u is replaced so the deep limit matches).
"""

import os

import numpy as np

DATA = os.environ.get("STW_DATA", "/data/stw")
RAW = os.path.join(DATA, "raw", "ocean")


def _read_two_col(path, scale):
    wl, v = [], []
    for line in open(path, encoding="latin-1"):
        parts = line.split()
        if len(parts) == 2:
            try:
                wl.append(float(parts[0]))
                v.append(float(parts[1]) * scale)
            except ValueError:
                pass
    return np.array(wl), np.array(v)


def load_tables():
    pf_wl, pf_a = _read_two_col(os.path.join(RAW, "pope_fry_1997", "pope97.txt"), 100.0)  # 1/cm -> 1/m
    sb_wl, sb_a = _read_two_col(os.path.join(RAW, "smith_baker_1981", "smith81.txt"), 100.0)
    rows = [l.strip().split(",") for l in open(os.path.join(RAW, "bricaud_1998", "aph_bricaud_1998.txt"))
            if l[:1].isdigit()]
    br = np.array([[float(x) for x in r] for r in rows])
    return {
        "pf_wl": pf_wl, "pf_a": pf_a, "sb_wl": sb_wl, "sb_a": sb_a,
        "br_wl": br[:, 0], "br_A": br[:, 3], "br_E": br[:, 4],
    }


T = load_tables()


def a_w(wl):
    wl = np.asarray(wl, float)
    inside = (wl >= T["pf_wl"][0]) & (wl <= T["pf_wl"][-1])
    return np.where(inside, np.interp(wl, T["pf_wl"], T["pf_a"]), np.interp(wl, T["sb_wl"], T["sb_a"]))


def bb_w(wl):
    return 0.5 * 0.00288 * (np.asarray(wl, float) / 500.0) ** -4.32


def a_ph(wl, chl):
    A = np.interp(wl, T["br_wl"], T["br_A"])
    E = np.interp(wl, T["br_wl"], T["br_E"])
    return A * chl ** E


def a_y(wl, chl, variant="mm01"):
    wl = np.asarray(wl, float)
    if variant == "mg09":
        return 0.065 * chl ** 0.63 * np.exp(-0.018 * (wl - 400.0))
    return 0.2 * (a_w(440.0) + a_ph(440.0, chl)) * np.exp(-0.014 * (wl - 440.0))


def bb_p(wl, chl):
    lc = np.log10(chl)
    nu = 0.5 * (lc - 0.3) if chl < 2.0 else 0.0
    return 0.416 * chl ** 0.766 * (0.002 + 0.01 * (0.5 - 0.25 * lc) * (np.asarray(wl, float) / 550.0) ** nu)


G_COEF = {"gordon88": (0.0949, 0.0794), "lee02": (0.089, 0.125)}


def iops(wl, chl, cdom="mm01"):
    a = a_w(wl) + a_ph(wl, chl) + a_y(wl, chl, cdom)
    bb = bb_w(wl) + bb_p(wl, chl)
    return a, bb


def rrs_deep(wl, chl, g="gordon88", cdom="mm01"):
    """Above-surface remote-sensing reflectance (sr^-1) of optically deep water."""
    a, bb = iops(wl, chl, cdom)
    u = bb / (a + bb)
    g0, g1 = G_COEF[g]
    r = g0 * u + g1 * u * u
    return 0.52 * r / (1.0 - 1.7 * r)


def rrs_shallow(wl, chl, depth_m, bottom_albedo, sun_zenith_deg=30.0, view_zenith_deg=0.0, g="gordon88",
                cdom="mm01"):
    """Lee et al. 1999 shallow-water Rrs (above surface), Lambertian bottom.

    The water-column term uses the same deep rrs as `rrs_deep` (so the deep
    limit is identical) instead of Lee's own rrs_dp = (0.084 + 0.17 u) u.
    """
    a, bb = iops(wl, chl, cdom)
    u = bb / (a + bb)
    k = a + bb
    n = 1.34
    cos_tw = np.cos(np.arcsin(np.sin(np.radians(sun_zenith_deg)) / n))
    cos_t = np.cos(np.arcsin(np.sin(np.radians(view_zenith_deg)) / n))
    g0, g1 = G_COEF[g]
    rrs_dp = g0 * u + g1 * u * u
    du_c = 1.03 * np.sqrt(1.0 + 2.4 * u)
    du_b = 1.04 * np.sqrt(1.0 + 5.4 * u)
    r = (rrs_dp * (1.0 - np.exp(-(1.0 / cos_tw + du_c / cos_t) * k * depth_m))
         + bottom_albedo / np.pi * np.exp(-(1.0 / cos_tw + du_b / cos_t) * k * depth_m))
    return 0.52 * r / (1.0 - 1.7 * r)
