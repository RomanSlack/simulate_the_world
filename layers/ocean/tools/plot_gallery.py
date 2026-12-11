"""Gallery images for ocean-0002/0003 from ocean-bench outputs in $STW_DATA/derived/ocean.

Run after `ocean-bench glint|albedo|colour`:
  /data/stw/.venv/bin/python layers/ocean/tools/plot_gallery.py <gallery-dir>
Writes 380-ocean-glint-vs-wind.png, 380-ocean-colour-vs-chl.png, 380-ocean-validation.png.
"""
import json
import os
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bio_optics as bo  # noqa: E402
import nomad_eval as ne  # noqa: E402

DER = os.path.join(bo.DATA, "derived", "ocean")


def srgb(x):
    x = np.clip(x, 0.0, 1.0)
    return np.where(x <= 0.0031308, 12.92 * x, 1.055 * x ** (1 / 2.4) - 0.055)


def glint_figure(out):
    meta = json.load(open(os.path.join(DER, "glint_quick.json")))
    w, h = meta["resolution"]
    colour = json.load(open(os.path.join(DER, "colour.json")))
    # Deep-water colour for chl 0.1 (swatch index nearest), as radiance per unit solar irradiance.
    sw = min(colour["swatches"], key=lambda s: abs(np.log10(s["chl"]) + 1.0))
    water = np.array(sw["rgb_rel_sun_y"])  # L_w / E_sun,Y per channel (1/sr)
    winds = [2.0, 7.0, 12.0]
    suns = [10.0, 30.0, 60.0]
    fig, axes = plt.subplots(len(suns), len(winds), figsize=(12, 6.2))
    exposure = 6.0  # display: value x exposure, then sRGB
    for i, sz in enumerate(suns):
        for j, wind in enumerate(winds):
            name = f"w{wind:g}_sz{sz:g}_wa0"
            img = np.fromfile(os.path.join(DER, "glint_quick", name + ".f32"), dtype="<f4").reshape(h, w)
            cos_s = np.cos(np.radians(sz))
            rgb = img[..., None] * np.ones(3) + water * cos_s
            ax = axes[i, j]
            ax.imshow(srgb(rgb * exposure), interpolation="bilinear")
            peak = next(c for c in meta["cases"] if c["case"] == name)
            ax.set_title(f"W {wind:g} m/s, sun zenith {sz:g} deg: peak rho_g {peak['rho_g_peak']:.2f}", fontsize=9)
            ax.set_xticks([])
            ax.set_yticks([])
    fig.suptitle("Sun glint from 700 km, nadir camera, 120 deg FOV (surface-leaving, atmosphere off; "
                 "wind up-sun; water chl 0.1 mg/m3)", fontsize=10)
    fig.tight_layout()
    fig.savefig(out, dpi=80)
    plt.close(fig)


def colour_figure(out):
    colour = json.load(open(os.path.join(DER, "colour.json")))
    sws = colour["swatches"]
    fig, (a0, a1) = plt.subplots(2, 1, figsize=(11, 6.5), gridspec_kw={"height_ratios": [1, 1.6]})
    exposure = 25.0
    for k, s in enumerate(sws):
        rgb = srgb(np.array(s["rgb_rel_sun_y"]) * np.pi * exposure)
        a0.add_patch(plt.Rectangle((k, 0), 0.95, 1, color=rgb))
        a0.text(k + 0.47, -0.25, f"{s['chl']:.2g}", ha="center", fontsize=8)
    a0.set_xlim(0, len(sws))
    a0.set_ylim(-0.45, 1.05)
    a0.axis("off")
    a0.set_title("Deep-water colour vs chlorophyll (mg/m3): spectral Rrs x TSIS sun, CIE 1931 to Rec.709, "
                 f"x{exposure:g} display exposure (red channel negative below about 0.3: out of gamut, clipped)",
                 fontsize=9)
    wl = np.arange(400, 701, 2.0)
    for chl in [0.01, 0.03, 0.1, 0.3, 1, 3, 10]:
        a1.plot(wl, bo.rrs_deep(wl, chl, "gordon88", "mg09"), label=f"chl {chl:g}")
    a1.set_xlabel("wavelength (nm)")
    a1.set_ylabel("Rrs (1/sr)")
    a1.set_title("Model Rrs spectra (Pope-Fry water, Bricaud 1998 phytoplankton, Morel-Gentili 2009 CDOM, "
                 "Morel-Maritorena 2001 bbp, Gordon 1988)", fontsize=9)
    a1.legend(fontsize=8)
    a1.grid(alpha=0.3)
    fig.tight_layout()
    fig.savefig(out, dpi=80)
    plt.close(fig)


def mss_elfouhaily(U, om):
    g, km, cm = 9.81, 370.0, 0.23
    k = np.logspace(-4, 5, 4000)
    omega = lambda k: np.sqrt(g * k * (1 + (k / km) ** 2))  # noqa: E731
    c = omega(k) / k
    kp = g * (om / U) ** 2
    cp = omega(kp) / kp
    z0 = 3.7e-5 * U * U / g * (U / cp) ** 0.9
    us = 0.41 * U / np.log(10 / z0)
    lpm = np.exp(-1.25 * (kp / k) ** 2)
    gam = 1.7 if om < 1 else 1.7 + 6 * np.log10(om)
    sig = 0.08 * (1 + 4 / om ** 3)
    jp = gam ** np.exp(-(np.sqrt(k / kp) - 1) ** 2 / (2 * sig * sig))
    fp = lpm * jp * np.exp(-om / np.sqrt(10) * (np.sqrt(k / kp) - 1))
    bl = 0.5 * 0.006 * np.sqrt(om) * cp / c * fp
    am = max(0.0, 0.01 * (1 + np.log(us / cm)) if us < cm else 0.01 * (1 + 3 * np.log(us / cm)))
    bh = 0.5 * am * cm / c * np.exp(-0.25 * (k / km - 1) ** 2) * lpm
    d = np.tanh(np.log(2) / 4 + 4 * (c / cp) ** 2.5 + 0.13 * us / cm * (cm / c) ** 2.5)
    lk = np.log(k)
    b = bl + bh
    return np.trapezoid(b * (0.5 + d / 4), lk), np.trapezoid(b * (0.5 - d / 4), lk)


def validation_figure(out):
    fig, ax = plt.subplots(2, 2, figsize=(12, 9))
    # (a) NOMAD
    recs = [r for r in ne.load_nomad() if r["depth"] > 200]
    a = ax[0, 0]
    for name, col in [("443", "tab:blue"), ("547", "tab:green"), ("667", "tab:red")]:
        s = [r for r in recs if f"rrs{name}" in r]
        m = np.array([r[f"rrs{name}"] for r in s])
        p = np.array([bo.rrs_deep(r[f"wl{name}"], r["chl"], "gordon88", "mg09") for r in s])
        apd = np.median(np.abs(p - m) / m) * 100
        a.scatter(m, p, s=3, alpha=0.3, color=col, label=f"{name} nm: n {len(s)}, median APD {apd:.1f}%")
    a.plot([1e-5, 0.03], [1e-5, 0.03], "k-", lw=0.8)
    a.set_xscale("log")
    a.set_yscale("log")
    a.set_xlim(1e-5, 0.03)
    a.set_ylim(1e-5, 0.03)
    a.set_xlabel("NOMAD measured Rrs (1/sr)")
    a.set_ylabel("model Rrs from in situ chl (1/sr)")
    a.set_title("ocean.rrs_vs_nomad (depth > 200 m; targets 20 / 20 / 50%)", fontsize=9)
    a.legend(fontsize=7, markerscale=4)
    # (b) albedo
    alb = json.load(open(os.path.join(DER, "albedo.json")))
    a = ax[0, 1]
    for wind, col in [(2.0, "tab:blue"), (7.0, "tab:green"), (15.0, "tab:red")]:
        rows = [r for r in alb["rows"] if r["wind"] == wind]
        sz = [r["sun_zenith_deg"] for r in rows]
        a.plot(sz, [r["brdf_albedo_single"] for r in rows], ":", color=col)
        a.plot(sz, [r["brdf_albedo_compensated"] for r in rows], "-", color=col, label=f"W {wind:g}: BRDF + compensation")
        a.plot(sz, [r["jin_surface"] for r in rows], "o", color=col, ms=4, mfc="none")
    a.plot([], [], "k:", label="single-scattering BRDF")
    a.plot([], [], "ko", mfc="none", label="Jin et al. COART fit")
    a.set_yscale("log")
    a.set_xlabel("sun zenith (deg)")
    a.set_ylabel("direct surface albedo")
    a.set_title(f"Surface albedo vs Jin; total incl. water: worst {alb['worst_total_minus_jin_to_60deg']:.4f} to 60 deg, "
                f"{alb['worst_total_minus_jin']:.4f} to 80", fontsize=9)
    a.legend(fontsize=7)
    a.grid(alpha=0.3)
    # (c) glint errors
    gl = json.load(open(os.path.join(DER, "glint_full.json" if os.path.exists(os.path.join(DER, "glint_full.json"))
                                      else "glint_quick.json")))
    a = ax[1, 0]
    cs = gl["cases"]
    x = np.arange(len(cs))
    a.bar(x - 0.2, [c["mean_rel_err"] for c in cs], 0.4, label="mean")
    a.bar(x + 0.2, [c["p95_rel_err"] for c in cs], 0.4, label="p95")
    a.set_yscale("log")
    a.set_xticks(x)
    a.set_xticklabels([c["case"].replace("_", " ") for c in cs], rotation=90, fontsize=6)
    a.set_ylabel("relative error, GPU f32 vs f64 reference")
    a.set_title(f"ocean.glint_radiance_err, {gl['resolution'][0]}x{gl['resolution'][1]} (targets 2% / 5%)", fontsize=9)
    a.legend(fontsize=7)
    # (d) slope budget
    a = ax[1, 1]
    ws = np.array([1, 2, 3, 5, 7, 10, 12, 15, 20], float)
    for om, ls in [(0.84, "-"), (2.0, "--"), (5.0, ":")]:
        up = [mss_elfouhaily(w, om)[0] for w in ws]
        cr = [mss_elfouhaily(w, om)[1] for w in ws]
        a.plot(ws, up, "tab:red", ls=ls, label=f"Elfouhaily up, Omega {om:g}")
        a.plot(ws, cr, "tab:blue", ls=ls, label=f"Elfouhaily cross, Omega {om:g}")
    a.plot(ws, 3.16e-3 * ws, "ro", ms=4, label="Cox-Munk up")
    a.plot(ws, 0.003 + 1.92e-3 * ws, "bo", ms=4, label="Cox-Munk cross")
    a.set_xlabel("wind speed (m/s)")
    a.set_ylabel("mean square slope")
    a.set_title("Slope budget: Elfouhaily spectrum vs Cox-Munk (fully developed exceeds it)", fontsize=9)
    a.legend(fontsize=6, ncol=2)
    a.grid(alpha=0.3)
    fig.tight_layout()
    fig.savefig(out, dpi=80)
    plt.close(fig)


def main():
    gdir = sys.argv[1]
    glint_figure(os.path.join(gdir, "380-ocean-glint-vs-wind.png"))
    colour_figure(os.path.join(gdir, "380-ocean-colour-vs-chl.png"))
    validation_figure(os.path.join(gdir, "380-ocean-validation.png"))
    for f in ["380-ocean-glint-vs-wind.png", "380-ocean-colour-vs-chl.png", "380-ocean-validation.png"]:
        print(f, os.path.getsize(os.path.join(gdir, f)))


if __name__ == "__main__":
    main()
