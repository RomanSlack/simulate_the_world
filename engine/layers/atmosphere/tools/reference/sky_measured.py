#!/usr/bin/env python3
"""sky_mc.py against published sky measurements (scout-skylight).

    python3 sky_measured.py kider [BETA SSA]   # daylight, spectral, absolute
    python3 sky_measured.py patat      # twilight zenith, B V R, absolute

kider: Kider et al. 2014 (ACM TOG 33(6), "A framework for the experimental comparison of solar
  and skydome illumination"), 81 spectral radiances per scan, Ithaca NY, 2013-05-27, clear.
  Aerosol as Bruneton 2016 (arXiv 1612.04336) used for the same day: AOD = 0.04 l_um^-0.8, single
  scattering albedo 0.8, phase function here the AERONET Egbert inversion of that day; grass
  albedo (Feister and Grewe 1995, his table). His AOD was fitted to these scans, so the mean level
  is a weak test; the shape over the dome and the colour are strong ones.
patat: Patat et al. 2006 (A&A 455, 385; astro-ph/0604128, Table 1), Paranal, 2,635 m, zenith
  within 40 deg: mag arcsec^-2 = a0 + a1 (z - 95) + a2 (z - 95)^2, scatter 0.12 to 0.29 mag.
  Johnson-Cousins zero points: Bessell, Castelli and Plez 1998, Table A2. Nothing fitted.
"""
import csv
import glob
import json
import math
import re
import sys

import numpy as np

import sky_mc as S

EXT = S.WORK / "ext"
GRASS = np.interp(S.WL, np.linspace(360, 800, 45), [
    0.018, 0.019, 0.019, 0.020, 0.022, 0.024, 0.027, 0.029, 0.030, 0.031, 0.032, 0.032, 0.032, 0.033, 0.035, 0.040, 0.055, 0.073, 0.084,
    0.089, 0.089, 0.079, 0.069, 0.063, 0.061, 0.057, 0.052, 0.051, 0.048, 0.042, 0.039, 0.035, 0.035, 0.043, 0.087, 0.156, 0.234, 0.334,
    0.437, 0.513, 0.553, 0.571, 0.579, 0.581, 0.587])


def egbert_phase():
    """Phase function (1/sr) on S.TH per wavelength, median of the day's retrievals, ln-ln in wavelength."""
    rows = list(csv.reader(open(EXT / "130527_130527_Egbert.pfn", errors="replace")))
    h = next(r for r in rows if len(r) > 3 and r[0].startswith("Date("))
    data = [r for r in rows if r and re.match(r"\d\d:\d\d:2013", r[0]) and len(r) > 300]
    cur = {}
    for w in (442, 674):
        c = [(float(x.split("[")[0]), i) for i, x in enumerate(h) if re.match(rf"[\d.]+\[{w}nm\]", x)][:83]
        th = np.array([t for t, _ in c])
        cur[w] = np.exp(np.interp(np.degrees(S.TH), th, np.log(np.median([[float(r[i]) for _, i in c] for r in data], 0))))
    out = []
    for w in S.WL:
        p = np.exp(np.log(cur[442]) + np.log(cur[674] / cur[442]) * math.log(w / 442) / math.log(674 / 442))
        out.append(p / (2 * math.pi * np.trapezoid(p * np.sin(S.TH), S.TH)))
    return np.array(out)


def sun_pos(minutes_utc):
    from datetime import datetime, timedelta, timezone
    sys.path.insert(0, str(S.HERE.parents[2] / "camera-optics/tools"))
    from sky_color_lrt import noaa_sun
    return noaa_sun(datetime(2013, 5, 27, tzinfo=timezone.utc) + timedelta(minutes=minutes_utc), 42.44337, -76.48163)


def kider(beta=0.04, ssa=0.8):
    aer = {"aod": beta * (S.WL / 1000) ** -0.8, "ssa": np.full(len(S.WL), ssa), "phase": egbert_phase(), "h_km": 1.2}
    atm = S.Atmosphere(0.25, aerosol=aer, albedo=GRASS)
    band = (S.WL >= 400) & (S.WL <= 700)
    res = []
    for hh, mm in ((9, 30), (11, 45), (13, 30)):
        el, saz = sun_pos((hh + 4) * 60 + mm)
        t = f"{hh:02d}.{mm:02d}.00"
        obs = {}
        for f in glob.glob(str(EXT / f"k/{t}/**/*.asd.rad.txt"), recursive=True):
            m = re.search(r"_-_(\d+)____([\d.]+)___([\d.]+)\.asd", f)
            d = np.loadtxt(f, skiprows=1)
            k = np.array([d[abs(d[:, 0] - w) <= 5, 1].mean() for w in S.WL])
            if int(m[1]) != 0:  # sample 0 (north) is faulty in every scan (Bruneton)
                obs[(-float(m[2]) % 360, float(m[3]))] = k  # their azimuth runs counterclockwise
        # Sun azimuth from the scan's own symmetry (their mount drifts), Rayleigh-shaped blue channel
        az = np.array([a for a, e in obs]); elv = np.array([e for a, e in obs])
        v = np.array([o[band].mean() for o in obs.values()])
        best = None
        for s in np.arange(saz - 20, saz + 20.1, 1.0):
            err = 0
            for e in set(elv):
                m = elv == e
                if m.sum() < 8:
                    continue
                a = az[m]; o = np.argsort(a); aa = np.concatenate([a[o] - 360, a[o], a[o] + 360]); vv = np.tile(v[m][o], 3)
                x = np.arange(20, 180, 5.0)
                err += np.abs(np.interp((s + x) % 360, aa, vv) - np.interp((s - x) % 360, aa, vv)).sum()
            best = min(best or (1e30, 0), (err, s))
        s_az = best[1]
        sol = np.interp(S.WL, np.arange(380, 781, 5), S.solar()) * 1e-3 / 1.0266 ** 1  # Earth-Sun distance on 27 May: 1.0132 AU
        for (a, e), o in sorted(obs.items(), key=lambda x: (x[0][1], x[0][0])):
            raz = abs((a - s_az + 180) % 360 - 180)
            ct = math.sin(math.radians(e)) * math.sin(math.radians(el)) + math.cos(math.radians(e)) * math.cos(math.radians(el)) * math.cos(math.radians(raz))
            if ct > math.cos(math.radians(20)):
                continue  # inside 20 deg of the sun the instrument's 1 deg field and the tripod shade matter
            q = S.path(atm, el, 90 - e, raz, 0.02, n=6000, steps=200)["total"]
            r = q * sol / o
            i = lambda w: int(np.argmin(abs(S.WL - w)))
            res.append({"t": t, "el": e, "raz": raz, "gamma": math.degrees(math.acos(ct)), "ratio": r.tolist(),
                        "mean": float((q * sol)[band].sum() / o[band].sum()),
                        "bg": float((r[i(450)] / r[i(550)])), "rg": float(r[i(630)] / r[i(550)])})
        x = [r for r in res if r["t"] == t]
        print(f"{t} sun el {el:.1f}, azimuth {saz:.0f} (scan symmetry {s_az:.0f}), {len(x)} samples")
        for lo, hi, n in ((10, 15, "12 deg"), (30, 35, "34 deg"), (50, 55, "53 deg"), (70, 91, "72, 90 deg")):
            y = [r for r in x if lo < r["el"] < hi]
            if y:
                print(f"   elevation {n:11s} model/measured 400-700 nm {np.mean([r['mean'] for r in y]):.3f} (sd {np.std([r['mean'] for r in y]):.3f})"
                      f"  450/550 {np.mean([r['bg'] for r in y]):.3f}  630/550 {np.mean([r['rg'] for r in y]):.3f}")
    m = np.array([r["mean"] for r in res])
    print(f"all {len(m)}: mean {m.mean():.3f}, rms {np.sqrt(((m - 1) ** 2).mean()):.3f}, rms about the mean {m.std() / m.mean():.3f};"
          f" 450/550 {np.mean([r['bg'] for r in res]):.3f}, 630/550 {np.mean([r['rg'] for r in res]):.3f}")
    (S.WORK / "kider.json").write_text(json.dumps(res))


# Bessell 1990 passbands, coarse (nm, response), enough for a smooth sky spectrum
BANDS = {"B": ([380, 390, 400, 410, 420, 430, 440, 450, 460, 470, 480, 490, 500, 510, 520, 530, 540, 550, 560],
               [0.134, 0.567, 0.920, 0.978, 1.0, 0.978, 0.935, 0.853, 0.740, 0.640, 0.536, 0.424, 0.325, 0.235, 0.150, 0.095, 0.043, 0.009, 0.0], 632e-11),
         "V": ([470, 480, 490, 500, 510, 520, 530, 540, 550, 560, 570, 580, 590, 600, 610, 620, 630, 640, 650, 660, 670, 680, 690, 700],
               [0.0, 0.03, 0.163, 0.458, 0.78, 0.967, 1.0, 0.973, 0.898, 0.792, 0.684, 0.574, 0.461, 0.359, 0.27, 0.197, 0.135, 0.081, 0.045, 0.025, 0.017, 0.013, 0.009, 0.0], 363.1e-11),
         "R": ([550, 560, 570, 580, 590, 600, 610, 620, 630, 640, 650, 660, 670, 680, 690, 700, 710, 720, 730, 740, 750, 760, 770, 780],
               [0.0, 0.23, 0.74, 0.91, 0.98, 1.0, 0.98, 0.96, 0.93, 0.90, 0.86, 0.81, 0.78, 0.72, 0.67, 0.61, 0.56, 0.51, 0.46, 0.40, 0.35, 0.30, 0.26, 0.21], 217.7e-11)}
FIT = {"B": (11.84, 1.411, -0.041, 0.12), "V": (11.84, 1.518, -0.057, 0.18), "R": (11.40, 1.567, -0.064, 0.29)}


def patat():
    atm = S.Atmosphere(1.3, 0.050, 0.15)
    sr2arc = (180 / math.pi * 3600) ** 2
    sol = np.interp(S.WL, np.arange(380, 781, 5), S.solar()) * 1e-3  # W m-2 nm-1
    for dep in (5.0, 6.0, 7.0, 8.0):
        L, se = [], []
        for zen, raz in ((0, 90), (25, 0), (25, 90), (25, 180)):  # Patat's fields lie within 40 deg of the zenith
            q = S.path(atm, -dep, zen, raz, 1.335, n=400_000)
            L.append(q["total"] * sol)
            se.append(q["se"][17] / q["total"][17])
        z = 95 + dep - 5
        print(f"sun -{dep:.0f} deg (zenith distance {z:.0f}); se {np.mean(se) / 2:.3f}")
        for b, (w, t, f0) in BANDS.items():
            r = np.interp(S.WL, w, t, left=0, right=0)
            m = [-2.5 * math.log10((l * r).sum() / r.sum() / sr2arc / (f0 * 1e-3 * 10)) for l in L]  # erg/s/cm2/A -> W/m2/nm: x 0.01
            a = FIT[b]
            obs = a[0] + a[1] * (z - 95) + a[2] * (z - 95) ** 2
            print(f"   {b}: model zenith {m[0]:.2f}, mean of the four {np.mean(m):.2f}; measured {obs:.2f} +- {a[3]:.2f} mag arcsec-2;"
                  f" model/measured {10 ** (-0.4 * (np.mean(m) - obs)):.2f}")


if __name__ == "__main__":
    {"kider": kider, "patat": patat}[sys.argv[1]](*map(float, sys.argv[2:]))
