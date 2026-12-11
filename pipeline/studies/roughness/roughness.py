"""terrain-0007: roughness statistics of Wasatch lidar by terrain class.

For every 1 km window chosen by select_windows.py (0.5 m UGS/UGRC 2013-2014 lidar) plus an
alpine set at Twin Peaks (1 m USGS 3DEP 2020 QL1, no 0.5 m coverage there):
  * radially averaged 2D power spectral density of elevation (plane removed, Hann window),
    normalised so that sum(P * dk^2) = variance; units m^4 (k in cycles/m),
  * per-octave RMS height (the amplitude table procedural refinement needs),
  * spectral slope beta (P ~ k^-beta) in wavelength bands, with spread across windows,
  * long wavelengths (90 m to 2 km) from Copernicus GLO-30 over 3.84 km windows centred on
    the same spots (consistency check where the two overlap),
  * slope distributions after block-averaging to 0.5, 1, 2, 4, 8, 16, 32 m,
  * the terrain/spectrum_slope_err validation (downsample to 4 m, refine to 0.5 m, compare
    the 1 to 4 m spectral slope) for three baseline refiners.
Results: results.json next to this script; plots to $STW_DATA/studies/roughness and gallery.
"""
import json
import sys
from pathlib import Path

import numpy as np
import rasterio
from pyproj import Transformer
from scipy.ndimage import map_coordinates, zoom

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from common import COP, GALLERY, LIDAR_2013_1M, MERGED_1M, RAW, WORK, read_utm_window  # noqa: E402

HERE = Path(__file__).resolve().parent
OUT = WORK / "roughness"
UGS_DIR = RAW / "ugrc_wasatch_2013_0p5m"
LIDAR_2020_1M = RAW / "usgs_3dep_1m/USGS_1M_12_x43y450_UT_StatewideNCentral_2020_A20.tif"
# Alpine windows around Broads Fork Twin Peaks (40.597 N, 111.722 W ~ E 438.9 km, N 4494.3 km).
ALPINE = [(438, 4493), (438, 4494), (439, 4493), (439, 4494)]
BANDS = {"1-4m": (1, 4), "4-32m": (4, 32), "32-256m": (32, 256)}
CLASS_ORDER = ["valley_floor", "alluvial_fan", "foothill", "steep_mountain", "alpine"]
SEED = 20261210


# ---------------------------------------------------------------- spectra
def detrend_plane(z):
    ny, nx = z.shape
    y, x = np.mgrid[0:ny, 0:nx]
    A = np.c_[x.ravel(), y.ravel(), np.ones(x.size)]
    c, *_ = np.linalg.lstsq(A, z.ravel(), rcond=None)
    return z - (A @ c).reshape(z.shape)


def psd2(z, dx):
    """Return (k grid in cycles/m, 2D PSD in m^4) with sum(P)*dk^2 = variance of the windowed field."""
    z = detrend_plane(z)
    ny, nx = z.shape
    w = np.outer(np.hanning(ny), np.hanning(nx))
    F = np.fft.fft2(z * w)
    P = np.abs(F) ** 2 * dx * dx / (nx * ny * np.mean(w**2))
    kx = np.fft.fftfreq(nx, dx)
    ky = np.fft.fftfreq(ny, dx)
    K = np.hypot(*np.meshgrid(kx, ky))
    return K, P


def radial(K, P, dx, n_per_octave=6, kmin=None):
    kmin = kmin or 2.0 / (K.shape[0] * dx)  # skip the lowest bins (window + detrend damage)
    kmax = 0.5 / dx
    edges = kmin * 2 ** (np.arange(0, np.log2(kmax / kmin) * n_per_octave + 1) / n_per_octave)
    idx = np.digitize(K.ravel(), edges)
    Pr = np.bincount(idx, P.ravel(), minlength=len(edges) + 1)[1:len(edges)]
    cnt = np.bincount(idx, minlength=len(edges) + 1)[1:len(edges)]
    kc = np.sqrt(edges[:-1] * edges[1:])
    ok = cnt > 0
    return kc[ok], Pr[ok] / cnt[ok]


def octave_sigma(K, P, dx, lam_lo, lam_hi):
    """RMS height (m) carried by wavelengths in [lam_lo, lam_hi)."""
    dk = 1.0 / (K.shape[0] * dx)
    m = (K > 1.0 / lam_hi) & (K <= 1.0 / lam_lo)
    return float(np.sqrt(P[m].sum() * dk * dk))


def fit_beta(k, P, lam_lo, lam_hi):
    m = (k >= 1.0 / lam_hi) & (k <= 1.0 / lam_lo)
    if m.sum() < 3:
        return None
    A = np.c_[np.log10(k[m]), np.ones(m.sum())]
    c, res, *_ = np.linalg.lstsq(A, np.log10(P[m]), rcond=None)
    return float(-c[0])


# ---------------------------------------------------------------- slope vs resolution
def block_mean(z, f):
    if f == 1:
        return z
    h, w = (z.shape[0] // f) * f, (z.shape[1] // f) * f
    return z[:h, :w].reshape(h // f, f, w // f, f).mean(axis=(1, 3))


def slope_stats(z, dx):
    gy, gx = np.gradient(z, dx)
    s = np.degrees(np.arctan(np.hypot(gx, gy)))[1:-1, 1:-1]
    return {"median": float(np.median(s)), "p90": float(np.percentile(s, 90)),
            "frac_gt_30": float((s > 30).mean()), "frac_gt_45": float((s > 45).mean())}


# ---------------------------------------------------------------- refinement validation
def synth_field(shape, dx, amp_fn, kcut, rng):
    """Gaussian random field with radial PSD amp_fn(k) for k > kcut (smooth 1-octave ramp), zero-mean."""
    ny, nx = shape
    K = np.hypot(*np.meshgrid(np.fft.fftfreq(nx, dx), np.fft.fftfreq(ny, dx)))
    ramp = np.clip(np.log2(np.maximum(K, 1e-12) / kcut), 0, 1)
    S = np.where(K > 0, amp_fn(np.maximum(K, 1e-12)), 0.0) * ramp
    noise = np.fft.fft2(rng.standard_normal(shape))
    # white noise has PSD = dx^2 per unit variance in our normalisation
    return np.real(np.fft.ifft2(noise * np.sqrt(S) / dx))


def refine(z4, mode, table=None, rng=None):
    """4 m -> 0.5 m. 'cubic': spline only. 'extrapolate': plus fBm with the power law fitted to the
    4 m data's own 8-64 m band. 'class_table': plus fBm following a measured class spectrum (from other windows)."""
    base = zoom(z4, 8, order=3, mode="nearest")
    if mode == "cubic":
        return base
    if mode == "extrapolate":
        K, P = psd2(z4, 4.0)
        k, Pr = radial(K, P, 4.0)
        m = (k >= 1 / 64) & (k <= 1 / 8)
        c = np.polyfit(np.log10(k[m]), np.log10(Pr[m]), 1)
        fn = lambda kk: 10 ** np.polyval(c, np.log10(kk))  # noqa: E731
    else:
        kt, Pt = table
        fn = lambda kk: 10 ** np.interp(np.log10(kk), np.log10(kt), np.log10(Pt))  # noqa: E731
    return base + synth_field(base.shape, 0.5, fn, 1 / 8.0, rng)


# ---------------------------------------------------------------- data access
def load_windows():
    """First 4 fetched windows per class (in select_windows.py's spread-out order) with < 1% nodata."""
    sel = json.loads((HERE / "windows.json").read_text())
    wins = []
    for c, v in sel.items():
        n = 0
        for w in v["ordered"]:
            p = UGS_DIR / f"{c}_{w['e_km']}_{w['n_km']}.tif"
            if n >= 4 or not p.exists():
                continue
            with rasterio.open(p) as s:
                if np.isnan(s.read(1)).mean() >= 0.01:
                    continue
            n += 1
            wins.append(dict(cls=c, e_km=w["e_km"], n_km=w["n_km"], src="ugs_2013_0p5m", path=str(p), dx=0.5,
                             tree_frac=w["tree"], slope_cop_med=w["slope_med"]))
    for e, n in ALPINE:
        wins.append(dict(cls="alpine", e_km=e, n_km=n, src="3dep_2020_1m", path=str(LIDAR_2020_1M), dx=1.0))
    return wins


def read_win(w):
    e, n = w["e_km"] * 1000, w["n_km"] * 1000
    z, _ = read_utm_window(w["path"], e, n, e + 1000, n + 1000)
    return z


def copernicus_window(e_c, n_c, n=128, d=30.0):
    to_ll = Transformer.from_crs("EPSG:26912", "EPSG:4326", always_xy=True)
    off = (np.arange(n) - n / 2 + 0.5) * d
    E, N = np.meshgrid(e_c + off, n_c - off)
    lon, lat = to_ll.transform(E, N)
    with rasterio.open(COP) as s:
        inv = ~s.transform
        col, row = inv * (lon, lat)
        r0, r1 = int(row.min()) - 3, int(row.max()) + 4
        c0, c1 = int(col.min()) - 3, int(col.max()) + 4
        z = s.read(1, window=((r0, r1), (c0, c1))).astype(np.float64)
    return map_coordinates(z, [row - 0.5 - r0, col - 0.5 - c0], order=3)


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    wins = load_windows()
    rng = np.random.default_rng(SEED)
    rows = []
    spectra = {}
    for w in wins:
        z = read_win(w)
        nanfrac = float(np.isnan(z).mean())
        if nanfrac > 0.01:
            print("skip (nodata)", w["cls"], w["e_km"], w["n_km"], nanfrac)
            continue
        if nanfrac > 0:
            z = np.where(np.isnan(z), np.nanmedian(z), z)
        dx = w["dx"]
        h_med = float(np.median(z))
        if w["cls"] == "alpine" and h_med < 2900:
            print("skip alpine window below 2,900 m", w["e_km"], w["n_km"], h_med)
            continue
        K, P = psd2(z, dx)
        k, Pr = radial(K, P, dx)
        r = dict(w, h_med=h_med, slope_by_res={}, beta={}, sigma_octave={})
        for name, (lo, hi) in BANDS.items():
            r["beta"][name] = fit_beta(k, Pr, lo, hi) if lo >= 2 * dx else None
        lam = 2 * dx * 2 ** np.arange(0, 11)
        for lo in lam:
            if lo * 2 <= 500:
                r["sigma_octave"][f"{lo:g}-{2 * lo:g}m"] = octave_sigma(K, P, dx, lo, 2 * lo)
        for f in (1, 2, 4, 8, 16, 32, 64):
            if dx * f <= 32:
                r["slope_by_res"][f"{dx * f:g}m"] = slope_stats(block_mean(z, f), dx * f)
        # Copernicus long-wave spectrum, same centre
        zc = copernicus_window(w["e_km"] * 1000 + 500, w["n_km"] * 1000 + 500)
        Kc, Pc = psd2(zc, 30.0)
        kc, Pcr = radial(Kc, Pc, 30.0, kmin=2.0 / (128 * 30.0))
        r["beta"]["cop_256-1000m"] = fit_beta(kc, Pcr, 256, 1000)
        r["beta"]["cop_90-256m"] = fit_beta(kc, Pcr, 90, 256)
        r["slope_cop30"] = slope_stats(zc[47:81, 47:81], 30.0)  # central ~1 km, same footprint as the lidar window
        # refinement validation (0.5 m windows only, the metric is defined at 0.5 m)
        if dx == 0.5:
            z4 = block_mean(z, 8)
            real = fit_beta(k, Pr, 1, 4)
            K4 = K
            r["refine"] = {"real_beta_1_4": real, "real_sigma_1_4": octave_sigma(K4, P, dx, 1, 4)}
            for mode in ("cubic", "extrapolate"):
                zr = refine(z4, mode, rng=rng)[: z.shape[0], : z.shape[1]]
                Kr, Prr = psd2(zr, 0.5)
                kr, Prr_r = radial(Kr, Prr, 0.5)
                r["refine"][mode] = {"beta_1_4": fit_beta(kr, Prr_r, 1, 4), "sigma_1_4": octave_sigma(Kr, Prr, 0.5, 1, 4)}
        spectra[f"{w['cls']}_{w['e_km']}_{w['n_km']}"] = {"k": k.tolist(), "P": Pr.tolist(), "kc": kc.tolist(), "Pc": Pcr.tolist(),
                                                          "cls": w["cls"], "dx": dx}
        rows.append(r)
        print(w["cls"], w["e_km"], w["n_km"], "h", round(h_med), "beta", {a: (round(b, 2) if b else None) for a, b in r["beta"].items()})

    # class-table refiner, leave-one-out within class
    by_cls = {}
    for r in rows:
        by_cls.setdefault(r["cls"], []).append(r)
    for c, lst in by_cls.items():
        for r in lst:
            if r["dx"] != 0.5:
                continue
            others = [spectra[f"{o['cls']}_{o['e_km']}_{o['n_km']}"] for o in lst if o is not r and o["dx"] == 0.5]
            if not others:
                continue
            kt = np.array(others[0]["k"])
            Pt = np.exp(np.mean([np.log(np.interp(kt, o["k"], o["P"])) for o in others], axis=0))
            z = read_win(r)
            z = np.where(np.isnan(z), np.nanmedian(z), z)
            zr = refine(block_mean(z, 8), "class_table", table=(kt, Pt), rng=rng)
            Kr, Prr = psd2(zr, 0.5)
            kr, Prr_r = radial(Kr, Prr, 0.5)
            r["refine"]["class_table"] = {"beta_1_4": fit_beta(kr, Prr_r, 1, 4), "sigma_1_4": octave_sigma(Kr, Prr, 0.5, 1, 4)}

    # cross-check: same steep window at 0.5 m (2013), 1 m (2013 3DEP product), 1 m (2020)
    xsel = json.loads((HERE / "windows.json").read_text())["steep_mountain"]["in_x43y450"][3]
    xe, xn = xsel["e_km"] * 1000, xsel["n_km"] * 1000
    cross = {}
    for name, path, dx in (("ugs_2013_0p5m", UGS_DIR / f"steep_mountain_{xsel['e_km']}_{xsel['n_km']}.tif", 0.5),
                           ("3dep_2013_1m", LIDAR_2013_1M, 1.0), ("3dep_2020_1m", LIDAR_2020_1M, 1.0)):
        if not Path(path).exists():
            continue
        z, _ = read_utm_window(str(path), xe, xn, xe + 1000, xn + 1000)
        if np.isnan(z).mean() > 0.01:
            cross[name] = "nodata"
            continue
        z = np.where(np.isnan(z), np.nanmedian(z), z)
        K, P = psd2(z, dx)
        k, Pr = radial(K, P, dx)
        cross[name] = {"k": k.tolist(), "P": Pr.tolist(), "beta_2_8": fit_beta(k, Pr, 2, 8), "beta_4_32": fit_beta(k, Pr, 4, 32),
                       "sigma_2_4": octave_sigma(K, P, dx, 2, 4), "sigma_4_8": octave_sigma(K, P, dx, 4, 8)}
        print("cross", name, cross[name]["beta_2_8"], cross[name]["beta_4_32"], cross[name]["sigma_2_4"])

    (OUT / "spectra.json").write_text(json.dumps({"windows": spectra, "cross": cross}))
    summary = summarise(rows)
    (HERE / "results.json").write_text(json.dumps({"summary": summary, "windows": rows,
                                                   "cross_check": {n: ({a: b for a, b in v.items() if a not in ("k", "P")} if isinstance(v, dict) else v)
                                                                   for n, v in cross.items()}}, indent=1))
    print(json.dumps(summary, indent=1))


def summarise(rows):
    out = {}
    for c in CLASS_ORDER:
        lst = [r for r in rows if r["cls"] == c]
        if not lst:
            continue
        s = {"n_windows": len(lst), "source": lst[0]["src"], "h_med": [round(r["h_med"]) for r in lst]}
        for b in list(BANDS) + ["cop_90-256m", "cop_256-1000m"]:
            v = [r["beta"][b] for r in lst if r["beta"].get(b) is not None]
            if v:
                s[f"beta_{b}"] = [round(float(np.mean(v)), 2), round(float(np.std(v, ddof=1)) if len(v) > 1 else 0.0, 2)]
        keys = lst[0]["sigma_octave"].keys()
        s["sigma_octave_m"] = {kk: [round(float(np.exp(np.mean(np.log([r["sigma_octave"][kk] for r in lst])))), 4),
                                    round(float(np.std([r["sigma_octave"][kk] for r in lst], ddof=1)) if len(lst) > 1 else 0.0, 4)]
                               for kk in keys}
        s["slope_median_by_res"] = {kk: round(float(np.mean([r["slope_by_res"][kk]["median"] for r in lst])), 1) for kk in lst[0]["slope_by_res"]}
        s["slope_p90_by_res"] = {kk: round(float(np.mean([r["slope_by_res"][kk]["p90"] for r in lst])), 1) for kk in lst[0]["slope_by_res"]}
        s["slope_median_cop30"] = round(float(np.mean([r["slope_cop30"]["median"] for r in lst])), 1)
        ref = [r["refine"] for r in lst if "refine" in r]
        if ref:
            s["refine"] = {"real_beta_1_4": round(float(np.mean([x["real_beta_1_4"] for x in ref])), 2)}
            for mode in ("cubic", "extrapolate", "class_table"):
                e = [abs(x[mode]["beta_1_4"] - x["real_beta_1_4"]) for x in ref if mode in x]
                a = [20 * np.log10(x[mode]["sigma_1_4"] / x["real_sigma_1_4"]) for x in ref if mode in x]
                if e:
                    # mean |dB| (the signed mean of a leave-one-out table is zero by construction)
                    s["refine"][mode] = {"spectrum_slope_err": round(float(np.mean(e)), 2),
                                         "amp_err_db_signed": round(float(np.mean(a)), 1),
                                         "amp_err_db_abs": round(float(np.mean(np.abs(a))), 1)}
            s["beta_1_4_window_std"] = round(float(np.std([x["real_beta_1_4"] for x in ref], ddof=1)), 2)
            s["sigma_1_4_window_spread_db"] = round(float(np.std([20 * np.log10(x["real_sigma_1_4"]) for x in ref], ddof=1)), 1)
        out[c] = s
    return out


if __name__ == "__main__":
    main()
