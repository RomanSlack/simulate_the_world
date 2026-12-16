#!/usr/bin/env python3
"""Build the star products of celestial-0005 (research profile).

Inputs under $STW_DATA/raw/celestial/ (see the layer README dataset table):
  hipparcos2007/hip2.dat.gz       van Leeuwen 2007 astrometry (I/311), epoch J1991.25
  hipparcos1997/hip_main.dat      ESA 1997 V and B-V (I/239)
  tycho2/tyc2.dat.*.gz            Hog et al. 2000 (I/259), positions at J2000
  gaia_dr3_hpx8/chunks/*.csv      server-side Gaia DR3 aggregate per HEALPix order 8
                                  (G >= 8): count, sum of G, BP, RP fluxes
and the engine's colour table (`celestial-sky colour-table`), so point stars
and the map use one photometric conversion.

Outputs under $STW_DATA/derived/celestial/:
  stars_v8_research.bin          point stars V < 8 (format: stars.rs parse_catalog)
  milky_way_hpx8_research.f32    RGB radiance (W m^-2 sr^-1), HEALPix order 8 nested,
                                 ICRS: all starlight fainter than the point cut
                                 (Gaia G >= 8, corrected for the V/G cut mismatch)
  milky_way_hpx8_tycho.f32       same from Hipparcos + Tycho-2 stars V >= 8 only
  s10v_hpx8.npz                  V-band surface brightness maps in S10 units:
                                 points (6.5 <= V < 8), faint_gaia, faint_tycho
  summary.json                   counts and totals
and a test fixture (100 random point stars + 3 high proper-motion stars
propagated by ERFA pmsafe to 2026-01-18 06:00 UTC) in tests/fixtures/.

Run with a Python that has numpy, healpy and pyerfa (e.g. $STW_DATA/tools/venv-sky2):
  python -I build_stars.py COLOUR_TABLE.csv
"""
import glob
import gzip
import json
import os
import pathlib
import struct
import sys

import erfa
import healpy as hp
import numpy as np

DATA = pathlib.Path(os.environ.get("STW_DATA", "/data/stw"))
RAW = DATA / "raw/celestial"
OUT = DATA / "derived/celestial"
FIX = pathlib.Path(__file__).resolve().parents[1] / "tests/fixtures"
ORDER = 8
NSIDE = 2 ** ORDER
NPIX = 12 * NSIDE * NSIDE
PIX_SR = 4 * np.pi / NPIX
PIX_DEG2 = PIX_SR * (180 / np.pi) ** 2
JD_J1991_25 = 2448349.0625
JD_J2000 = 2451545.0
V_CUT = 8.0
# Gaia (E)DR3 VEGAMAG zero points (Riello et al. 2021, A&A 649, A3; ESA file
# GaiaEDR3_passbands_zeropoints_version2/zeropt.dat).
ZP_G, ZP_BP, ZP_RP = 25.6874, 25.3385, 24.7479


def gaia_g_minus_v(bp_rp):
    """Gaia DR3 documentation Table 5.9: G - V vs BP - RP (sigma 0.030)."""
    c = bp_rp
    return -0.02704 + 0.01424 * c - 0.2156 * c ** 2 + 0.01426 * c ** 3


def gaia_bp_rp_from_bv(bv):
    """Table 5.9: BP - RP vs B - V (sigma 0.066), valid -0.5 .. 3.5."""
    x = np.clip(bv, -0.5, 3.5)
    return 0.06483 + 1.575 * x - 0.7815 * x ** 2 + 0.5707 * x ** 3 - 0.176 * x ** 4 + 0.01916 * x ** 5


_BV_GRID = np.linspace(-0.5, 3.5, 4001)
_BPRP_GRID = gaia_bp_rp_from_bv(_BV_GRID)


def gaia_bv_from_bp_rp(bp_rp):
    """Invert Table 5.9 (monotonic over the grid)."""
    assert np.all(np.diff(_BPRP_GRID) > 0)
    return np.interp(bp_rp, _BPRP_GRID, _BV_GRID)


def load_colour_table(path):
    d = np.loadtxt(path, delimiter=",", skiprows=1)
    return d[:, 0], d[:, 2:5]


def rgb_of(v, bv, table):
    bvs, rgb0 = table
    s = 10 ** (-0.4 * v)
    out = np.stack([np.interp(bv, bvs, rgb0[:, c]) for c in range(3)], -1) * s[:, None]
    return np.maximum(out, 0)


def read_hipparcos():
    hip, ra, dec, plx, pmra, pmde, bv2 = [], [], [], [], [], [], []
    with gzip.open(RAW / "hipparcos2007/hip2.dat.gz", "rt") as f:
        for line in f:
            hip.append(int(line[0:6]))
            ra.append(float(line[15:28]))
            dec.append(float(line[29:42]))
            plx.append(float(line[43:50]))
            pmra.append(float(line[51:59]))
            pmde.append(float(line[60:68]))
            s = line[152:158].strip()
            bv2.append(float(s) if s else np.nan)
    vmag, bv1 = {}, {}
    with open(RAW / "hipparcos1997/hip_main.dat") as f:
        for line in f:
            p = line.split("|")
            h = int(p[1])
            vmag[h] = float(p[5]) if p[5].strip() else np.nan
            bv1[h] = float(p[37]) if p[37].strip() else np.nan
    hip = np.array(hip)
    v = np.array([vmag.get(h, np.nan) for h in hip])
    bv = np.array(bv2)
    fill = np.isnan(bv)
    bv[fill] = np.array([bv1.get(h, np.nan) for h in hip[fill]])
    return dict(id=hip, ra=np.array(ra), dec=np.array(dec), plx=np.array(plx), pmra=np.array(pmra),
                pmde=np.array(pmde), v=v, bv=bv, epoch=np.full(len(hip), JD_J1991_25))


def read_tycho2():
    """Tycho-2 stars without a HIP number. V and B-V from BT, VT (ESA 1997,
    Vol. 1, Sect. 1.3, Appendix 4: V = VT - 0.090 (BT - VT), B-V = 0.850 (BT - VT))."""
    cols = {k: [] for k in ("id", "ra", "dec", "pmra", "pmde", "v", "bv", "epoch", "colour_known")}
    for fn in sorted(glob.glob(str(RAW / "tycho2/tyc2.dat.*.gz"))):
        with gzip.open(fn, "rt") as f:
            for line in f:
                p = line.split("|")
                if p[23][:6].strip():
                    continue  # in Hipparcos
                t1, t2, t3 = (int(x) for x in p[0].split())
                bt = float(p[17]) if p[17].strip() else np.nan
                vt = float(p[19]) if p[19].strip() else np.nan
                if np.isnan(bt) and np.isnan(vt):
                    continue
                if not np.isnan(bt) and not np.isnan(vt):
                    v, bv, known = vt - 0.090 * (bt - vt), 0.850 * (bt - vt), True
                elif not np.isnan(vt):
                    v, bv, known = vt, 0.65, False
                else:
                    v, bv, known = bt - 0.65, 0.65, False
                if p[1].strip() == "X":  # no mean position: observed position, no pm
                    ra, dec = float(p[24]), float(p[25])
                    ep = 2448349.0625 + (1990.0 + float(p[26]) - 1991.25) * 365.25
                    pmra = pmde = 0.0
                else:
                    ra, dec = float(p[2]), float(p[3])
                    ep = JD_J2000
                    pmra = float(p[4]) if p[4].strip() else 0.0
                    pmde = float(p[5]) if p[5].strip() else 0.0
                cols["id"].append(t1 * 100000 + t2)
                cols["ra"].append(np.radians(ra))
                cols["dec"].append(np.radians(dec))
                cols["pmra"].append(pmra)
                cols["pmde"].append(pmde)
                cols["v"].append(v)
                cols["bv"].append(bv)
                cols["epoch"].append(ep)
                cols["colour_known"].append(known)
                _ = t3
    out = {k: np.array(v) for k, v in cols.items()}
    out["plx"] = np.zeros(len(out["id"]))
    return out


def write_stars(path, s, source):
    n = len(s["id"])
    with open(path, "wb") as f:
        f.write(b"STWSTARS" + struct.pack("<II", 1, n))
        for i in range(n):
            f.write(struct.pack("<IB3x7d2f", int(s["id"][i]), int(source[i]), s["ra"][i], s["dec"][i], s["epoch"][i],
                                s["pmra"][i], s["pmde"][i], s["plx"][i], 0.0, s["v"][i], s["bv"][i]))


def hpx_of(ra, dec):
    return hp.ang2pix(NSIDE, np.pi / 2 - dec, ra, nest=True)


def bincount3(pix, rgb):
    return np.stack([np.bincount(pix, rgb[:, c], minlength=NPIX) for c in range(3)], -1)


def read_gaia():
    files = sorted(glob.glob(str(RAW / "gaia_dr3_hpx8/chunks/L*.csv")))
    n = np.zeros(NPIX)
    g = np.zeros(NPIX)
    bp = np.zeros(NPIX)
    rp = np.zeros(NPIX)
    for fn in files:
        d = np.genfromtxt(fn, delimiter=",", skip_header=1)
        if d.size == 0:
            continue
        d = np.atleast_2d(d)
        i = d[:, 0].astype(int)
        n[i] += d[:, 1]
        g[i] += np.nan_to_num(d[:, 2])
        bp[i] += np.nan_to_num(d[:, 3])
        rp[i] += np.nan_to_num(d[:, 4])
    return files, n, g, bp, rp


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    table = load_colour_table(sys.argv[1])
    summary = {}

    hip = read_hipparcos()
    ok = ~np.isnan(hip["v"])
    summary["hipparcos_rows"] = int(len(ok))
    summary["hipparcos_without_v"] = int((~ok).sum())
    nobv = ok & np.isnan(hip["bv"])
    summary["hipparcos_without_bv_set_0.65"] = int(nobv.sum())
    hip["bv"][nobv] = 0.65
    hip = {k: v[ok] for k, v in hip.items()}
    tyc = read_tycho2()
    summary["tycho2_non_hip_rows"] = int(len(tyc["id"]))
    summary["tycho2_colour_unknown"] = int((~tyc["colour_known"]).sum())

    # Point stars: V < 8.
    hp_pt = hip["v"] < V_CUT
    ty_pt = tyc["v"] < V_CUT
    pts = {k: np.concatenate([hip[k][hp_pt], tyc[k][ty_pt]]) for k in ("id", "ra", "dec", "pmra", "pmde", "plx", "v", "bv", "epoch")}
    src = np.concatenate([np.full(hp_pt.sum(), 1), np.full(ty_pt.sum(), 2)])
    order = np.argsort(pts["v"])
    pts = {k: v[order] for k, v in pts.items()}
    src = src[order]
    write_stars(OUT / "stars_v8_research.bin", pts, src)
    summary["point_stars"] = int(len(src))
    summary["point_stars_hipparcos"] = int(hp_pt.sum())
    summary["point_stars_tycho2"] = int(ty_pt.sum())
    rgb_pts = rgb_of(pts["v"], pts["bv"], table)
    summary["point_stars_irradiance_rgb_w_m2"] = rgb_pts.sum(0).tolist()

    # Faint catalogue stars (V >= 8), Hipparcos + Tycho-2: the "Tycho-only" map.
    fv = np.concatenate([hip["v"][~hp_pt], tyc["v"][~ty_pt]])
    fbv = np.concatenate([hip["bv"][~hp_pt], tyc["bv"][~ty_pt]])
    fra = np.concatenate([hip["ra"][~hp_pt], tyc["ra"][~ty_pt]])
    fdec = np.concatenate([hip["dec"][~hp_pt], tyc["dec"][~ty_pt]])
    fpix = hpx_of(fra, fdec)
    frgb = rgb_of(fv, fbv, table)
    tycho_map = bincount3(fpix, frgb) / PIX_SR
    tycho_map.astype("<f4").tofile(OUT / "milky_way_hpx8_tycho.f32")
    summary["faint_catalogue_stars"] = int(len(fv))
    summary["faint_catalogue_irradiance_rgb_w_m2"] = frgb.sum(0).tolist()

    # V-band S10 maps (one V = 10 star per square degree = 1 S10).
    s10 = lambda pix, v: np.bincount(pix, 10 ** (-0.4 * (v - 10)), minlength=NPIX) / PIX_DEG2  # noqa: E731
    ppix = hpx_of(pts["ra"], pts["dec"])
    mid = pts["v"] >= 6.5
    s10_points = s10(ppix[mid], pts["v"][mid])
    s10_tycho = s10(fpix, fv)

    # Gaia aggregate.
    files, n, g, bp, rp = read_gaia()
    summary["gaia_chunks"] = len(files)
    have = g > 0
    summary["gaia_pixels_with_data"] = int(have.sum())
    summary["gaia_sources_g_ge_8"] = float(n.sum())
    gmag = np.where(have, -2.5 * np.log10(np.where(have, g, 1)) + ZP_G, np.inf)
    col = (bp > 0) & (rp > 0)
    bp_rp = np.where(col, -2.5 * np.log10(np.where(col, bp, 1) / np.where(col, rp, 1)) + ZP_BP - ZP_RP, 0.82)
    vmag = gmag - gaia_g_minus_v(bp_rp)
    bv = gaia_bv_from_bp_rp(bp_rp)
    gaia_rgb = np.zeros((NPIX, 3))
    gaia_rgb[have] = rgb_of(vmag[have], bv[have], table)
    s10_gaia = np.where(have, 10 ** (-0.4 * (vmag - 10)), 0) / PIX_DEG2

    # Cut mismatch: catalogue stars on either side of V = 8 vs G = 8.
    def g_est(v, bv):
        return v + gaia_g_minus_v(gaia_bp_rp_from_bv(bv))
    allv = np.concatenate([pts["v"], fv])
    allbv = np.concatenate([pts["bv"], fbv])
    allpix = np.concatenate([ppix, fpix])
    allrgb = np.concatenate([rgb_pts, frgb])
    gest = g_est(allv, allbv)
    add = (allv >= V_CUT) & (gest < 8)    # not drawn, not in the Gaia query: add
    sub = (allv < V_CUT) & (gest >= 8)    # drawn and in the Gaia query: remove
    corr = bincount3(allpix[add], allrgb[add]) - bincount3(allpix[sub], allrgb[sub])
    summary["cut_mismatch_add_stars"] = int(add.sum())
    summary["cut_mismatch_remove_stars"] = int(sub.sum())
    summary["cut_mismatch_net_rgb_w_m2"] = corr.sum(0).tolist()
    s10_gaia = s10_gaia + s10(allpix[add], allv[add]) - s10(allpix[sub], allv[sub])
    research_map = np.maximum(gaia_rgb + corr, 0) / PIX_SR
    research_map.astype("<f4").tofile(OUT / "milky_way_hpx8_research.f32")
    summary["gaia_map_irradiance_rgb_w_m2"] = (research_map * PIX_SR).sum(0).tolist()
    np.savez_compressed(OUT / "s10v_hpx8.npz", points=s10_points, faint_tycho=s10_tycho, faint_gaia=s10_gaia,
                        gaia_have=have)

    # ERFA fixture: 100 random point stars plus Barnard's star, 61 Cyg A, Kapteyn's star.
    rng = np.random.default_rng(20261210)
    idx = list(rng.choice(np.where(src == 1)[0], 90, replace=False)) + list(rng.choice(np.where(src == 2)[0], 10, replace=False))
    for h in (87937, 104214, 24186):
        j = np.where(hip["id"] == h)[0]
        if len(j):
            pts_j = j[0]
            idx.append(("hip", pts_j))
    t2_jd1, t2_jd2 = erfa.utctai(*erfa.dtf2d("UTC", 2026, 1, 18, 6, 0, 0.0))
    t2_jd1, t2_jd2 = erfa.taitt(t2_jd1, t2_jd2)
    rows = []
    for k in idx:
        if isinstance(k, tuple):
            j = k[1]
            s = {kk: hip[kk][j] for kk in ("id", "ra", "dec", "pmra", "pmde", "plx", "v", "bv", "epoch")}
            sid = 1
        else:
            s = {kk: pts[kk][k] for kk in ("id", "ra", "dec", "pmra", "pmde", "plx", "v", "bv", "epoch")}
            sid = int(src[k])
        mas = np.pi / 180 / 3600e3
        pmr = s["pmra"] * mas / np.cos(s["dec"])
        ra2, dec2, *_ = erfa.pmsafe(s["ra"], s["dec"], pmr, s["pmde"] * mas, s["plx"] * 1e-3, 0.0,
                                    s["epoch"], 0.0, t2_jd1, t2_jd2)
        f = [float(s[k]) for k in ("ra", "dec", "epoch", "pmra", "pmde", "plx")] + [float(ra2), float(dec2)]
        rows.append(f"{int(s['id'])},{sid}," + ",".join(repr(x) for x in f))
    FIX.mkdir(parents=True, exist_ok=True)
    (FIX / "stars_erfa_pmsafe.csv").write_text(
        f"# ERFA {erfa.__version__} pmsafe, catalogue epoch -> JD(TT) {t2_jd1!r}+{t2_jd2!r} (2026-01-18 06:00 UTC); rv = 0\n"
        "# id,source,ra_rad,dec_rad,epoch_jd_tt,pmra_cosdec_mas_yr,pmdec_mas_yr,plx_mas,ra2_rad,dec2_rad\n"
        + "\n".join(rows) + "\n")
    summary["erfa_fixture_rows"] = len(rows)

    # Apparent places: the 30 brightest point stars seen from Twin Peaks at the
    # same instant, ERFA atco13 (IAU 2006/2000A, refraction off, UT1 = UTC,
    # no polar motion), from the catalogue place propagated by pmsafe.
    utc1, utc2 = erfa.dtf2d("UTC", 2026, 1, 18, 6, 0, 0.0)
    rows = []
    for k in range(30):
        s = {kk: pts[kk][k] for kk in ("id", "ra", "dec", "pmra", "pmde", "plx", "epoch")}
        mas = np.pi / 180 / 3600e3
        pmr = s["pmra"] * mas / np.cos(s["dec"])
        ra2, dec2, *_ = erfa.pmsafe(s["ra"], s["dec"], pmr, s["pmde"] * mas, s["plx"] * 1e-3, 0.0,
                                    s["epoch"], 0.0, t2_jd1, t2_jd2)
        aob, zob, *_ = erfa.atco13(ra2, dec2, 0.0, 0.0, 0.0, 0.0, utc1, utc2, 0.0,
                                   np.radians(-111.660), np.radians(40.659), 3456.0, 0.0, 0.0,
                                   0.0, 0.0, 0.0, 0.55)
        rows.append(f"{int(s['id'])},{float(ra2)!r},{float(dec2)!r},{float(aob)!r},{float(np.pi / 2 - zob)!r}")
    (FIX / "stars_erfa_altaz.csv").write_text(
        "# ERFA atco13 at Twin Peaks (40.659 N, 111.660 W, 3456 m), 2026-01-18 06:00 UTC, UT1=UTC, no refraction\n"
        "# id,ra_rad(ICRS at epoch),dec_rad,az_rad(N through E),el_rad\n" + "\n".join(rows) + "\n")
    (OUT / "summary.json").write_text(json.dumps(summary, indent=1))
    print(json.dumps(summary, indent=1))


if __name__ == "__main__":
    main()
