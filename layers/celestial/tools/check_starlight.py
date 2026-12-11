#!/usr/bin/env python3
"""Integrated starlight of the celestial-0005 extract vs Pioneer 10 (Toller 1981,
via Leinert et al. 1998 Tables 34 to 36), and the Tycho-only deficit vs Gaia.

Our V-band surface brightness in S10 units (one V = 10 star per square degree)
counts every catalogue star with V >= 6.5 (Leinert's tables exclude brighter
stars): point stars 6.5 <= V < 8 plus the faint map (Gaia, or Hipparcos +
Tycho-2 only). Pioneer's blue (440 nm) and red (640 nm) values in S10sun units
are combined to V (550 nm) by log-linear interpolation in wavelength:
V = B^0.45 R^0.55 (in S10sun units a solar-type spectrum reads the same in
every band, and 1 S10sun = 1 S10 at V; Leinert Table 2).

Each Pioneer cell (l, b) is compared with the mean of our map over
l +/- 5 deg and b over half the distance to the neighbouring grid latitudes.

Usage: python -I check_starlight.py OUT.json [CHART.png]
"""
import json
import os
import pathlib
import sys

import healpy as hp
import numpy as np

DATA = pathlib.Path(os.environ.get("STW_DATA", "/data/stw"))
FIX = pathlib.Path(__file__).resolve().parents[1] / "tests/fixtures"
NSIDE = 256
BGRID = np.array([-80, -70, -60, -50, -40, -30, -24, -20, -16, -12, -8, -4, 0, 4, 8, 12, 16, 20, 24, 30, 40, 50, 60, 70, 80])


def table(name):
    rows = [l.strip().split(",") for l in open(FIX / name) if not l.startswith("#") and l.strip()]
    return np.array([[float(x) if x != "-" else np.nan for x in r[1:]] for r in rows])


def main():
    m = np.load(DATA / "derived/celestial/s10v_hpx8.npz")
    pts, gaia, tycho, have = m["points"], m["faint_gaia"], m["faint_tycho"], m["gaia_have"]
    ours_gaia = pts + gaia
    ours_tycho = pts + tycho
    theta, phi = hp.pix2ang(NSIDE, np.arange(12 * NSIDE * NSIDE), nest=True)
    rot = hp.Rotator(coord=["C", "G"])
    gt, gp = rot(theta, phi)
    gb = 90 - np.degrees(gt)
    gl = np.degrees(gp) % 360

    blue, red = table("leinert1998_table35_blue.csv"), table("leinert1998_table36_red.csv")
    pv = blue ** 0.45 * red ** 0.55
    edges = np.concatenate([[-85], (BGRID[1:] + BGRID[:-1]) / 2, [85]])
    lbin = np.floor(((gl + 5) % 360) / 10).astype(int)  # 0..35, centred on 0,10,..
    bbin = np.digitize(gb, edges) - 1
    ok = (bbin >= 0) & (bbin < len(BGRID))

    def cellmean(v):
        s = np.zeros((36, len(BGRID)))
        c = np.zeros((36, len(BGRID)))
        np.add.at(s, (lbin[ok], bbin[ok]), v[ok])
        np.add.at(c, (lbin[ok], bbin[ok]), 1)
        return s / c

    og, ot = cellmean(ours_gaia), cellmean(ours_tycho)
    valid = ~np.isnan(pv)
    r_g = og[valid] / pv[valid]
    r_t = ot[valid] / pv[valid]
    b0 = BGRID == 0

    def cap(v, b_sign):
        sel = gb * b_sign > 85
        return float(v[sel].mean())

    res = {
        "method": __doc__.split("\n\n")[1].replace("\n", " "),
        "gaia_pixel_coverage": float(have.mean()),
        "ngp": {"pioneer_V": 29 ** 0.45 * 31 ** 0.55, "pioneer_blue_table34": 29, "pioneer_red_table34": 31,
                "ours_gaia": cap(ours_gaia, 1), "ours_tycho_only": cap(ours_tycho, 1)},
        "sgp": {"pioneer_blue_table34": 33, "ours_gaia": cap(ours_gaia, -1), "ours_tycho_only": cap(ours_tycho, -1)},
        "plane_b0_longitude_mean": {"pioneer_V": float(np.nanmean(pv[:, b0])), "ours_gaia": float(np.nanmean(og[:, b0])),
                                    "ours_tycho_only": float(np.nanmean(ot[:, b0]))},
        "all_cells": {"n": int(valid.sum()), "median_ratio_gaia": float(np.median(r_g)),
                      "mean_ratio_gaia": float(np.mean(r_g)), "rms_log_ratio_gaia": float(np.sqrt(np.mean(np.log(r_g) ** 2))),
                      "sum_ratio_gaia": float(og[valid].sum() / pv[valid].sum()),
                      "median_ratio_tycho_only": float(np.median(r_t)), "sum_ratio_tycho_only": float(ot[valid].sum() / pv[valid].sum())},
        "tycho_over_gaia_faint_allsky": float(tycho.sum() / gaia.sum()),
    }
    res["ngp"]["ratio_gaia"] = res["ngp"]["ours_gaia"] / res["ngp"]["pioneer_V"]
    res["sgp"]["ratio_gaia"] = res["sgp"]["ours_gaia"] / res["sgp"]["pioneer_blue_table34"]
    res["plane_b0_longitude_mean"]["ratio_gaia"] = res["plane_b0_longitude_mean"]["ours_gaia"] / res["plane_b0_longitude_mean"]["pioneer_V"]
    # Tycho-only deficit by |b| band.
    bands = [(0, 10), (10, 30), (30, 60), (60, 90)]
    res["tycho_over_gaia_faint_by_abs_b"] = {f"{a}-{b}": float(tycho[(abs(gb) >= a) & (abs(gb) < b)].sum() / gaia[(abs(gb) >= a) & (abs(gb) < b)].sum()) for a, b in bands}
    pathlib.Path(sys.argv[1]).write_text(json.dumps(res, indent=1))
    print(json.dumps(res, indent=1))

    if len(sys.argv) > 2:
        import matplotlib
        matplotlib.use("Agg")
        import matplotlib.pyplot as plt
        fig, ax = plt.subplots(1, 2, figsize=(12, 4.6), dpi=110)
        prof = lambda a: np.nanmean(a, 0)  # noqa: E731
        ax[0].semilogy(BGRID, prof(np.where(valid, pv, np.nan)), "ko-", label="Pioneer 10 (Toller 1981), V from 440/640 nm")
        ax[0].semilogy(BGRID, prof(np.where(valid, og, np.nan)), "C0s-", label="engine: Hipparcos/Tycho-2 points + Gaia DR3 map")
        ax[0].semilogy(BGRID, prof(np.where(valid, ot, np.nan)), "C1^--", label="engine, catalogue stars only (no Gaia)")
        ax[0].set_xlabel("galactic latitude b (deg)")
        ax[0].set_ylabel("integrated starlight, S10(V) (stars V >= 6.5)")
        ax[0].set_title("Longitude-averaged starlight vs galactic latitude", fontsize=9)
        ax[0].legend(fontsize=7)
        ax[1].semilogy(np.arange(0, 360, 10), pv[:, b0][:, 0], "ko-", label="Pioneer 10, b = 0")
        ax[1].semilogy(np.arange(0, 360, 10), og[:, b0][:, 0], "C0s-", label="engine (Gaia map), b = 0")
        ax[1].semilogy(np.arange(0, 360, 10), ot[:, b0][:, 0], "C1^--", label="engine, catalogue only")
        ax[1].set_xlabel("galactic longitude l (deg)")
        ax[1].set_title(f"Galactic plane. All {valid.sum()} cells: median ratio engine/Pioneer {np.median(r_g):.2f}", fontsize=9)
        ax[1].legend(fontsize=7)
        fig.tight_layout()
        fig.savefig(sys.argv[2])


if __name__ == "__main__":
    main()
