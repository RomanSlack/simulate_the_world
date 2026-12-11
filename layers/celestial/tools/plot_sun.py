#!/usr/bin/env python3
"""Gallery figure for celestial-0004 from the JSON of `celestial-sun`.

Left: the Sun's disc rendered from the engine's Rec.709 radiance polynomials
(absolute W m^-2 sr^-1), one fixed linear exposure, sRGB encoded. Right: the
centre-to-limb profile per channel and Neckel and Labs 1994 at 450/550/650 nm,
with the TSIS-1 HSRS spectrum below.

Usage: python3 plot_sun.py sun.json out.png
"""
import json
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402


def srgb(x):
    x = np.clip(x, 0, 1)
    return np.where(x <= 0.0031308, 12.92 * x, 1.055 * x ** (1 / 2.4) - 0.055)


def main():
    d = json.load(open(sys.argv[1]))
    coeffs = np.array(d["radiance_coeffs"])  # [3][6]
    n = 900
    y, x = np.mgrid[-1:1:n * 1j, -1:1:n * 1j] * 1.08
    s2 = x * x + y * y
    mu = np.sqrt(np.clip(1 - s2, 0, 1))
    rad = np.stack([np.polyval(c[::-1], mu) for c in coeffs], -1)
    rad[s2 > 1] = 0
    centre = coeffs.sum(1)
    k = 1.0 / centre.max()  # exposure: brightest channel at the centre -> 1.0
    img = srgb(rad * k)

    fig = plt.figure(figsize=(12, 5.6), dpi=110)
    ax = fig.add_axes([0.03, 0.04, 0.40, 0.80])
    ax.imshow(img, extent=[-1.08, 1.08, -1.08, 1.08])
    ax.set_axis_off()
    ax.set_title("Sun outside the atmosphere, engine radiance (linear Rec.709, sRGB encoded)\n"
                 f"fixed exposure: display 1.0 = {centre.max():.3g} W m$^{{-2}}$ sr$^{{-1}}$ (red channel at centre)\n"
                 f"centre luminance {d['centre_luminance_cd_m2']:.3g} cd/m$^2$", fontsize=8.5)

    ax2 = fig.add_axes([0.49, 0.56, 0.48, 0.36])
    m = np.array(d["mu"])
    r = np.sqrt(1 - m * m)
    for c, col, lab in zip(coeffs, ["#d62728", "#2ca02c", "#1f77b4"], ["R", "G", "B"]):
        p = np.polyval(c[::-1], m)
        ax2.plot(r, p / p[-1], color=col, lw=2, label=f"engine {lab} channel")
    for key, ls in [("ld_450", ":"), ("ld_550", "--"), ("ld_650", "-.")]:
        ax2.plot(r, d[key], "k", ls=ls, lw=1, label=f"Neckel & Labs 1994, {key[3:6]} nm")
    ax2.set_xlabel("fraction of disc radius  r/R = sqrt(1 - mu^2)", fontsize=8)
    ax2.set_ylabel("I(r) / I(centre)", fontsize=8)
    ax2.set_xlim(0, 1)
    ax2.set_ylim(0, 1.02)
    ax2.legend(fontsize=7, loc="lower left")
    ax2.tick_params(labelsize=7)
    ax2.set_title("Limb darkening: centre/mean 1.24 (G); limb is darker and redder", fontsize=8.5)

    ax3 = fig.add_axes([0.49, 0.1, 0.48, 0.32])
    ax3.plot(d["wl"], d["spectrum"], lw=0.5, color="k")
    ax3.set_xlabel("wavelength (nm)", fontsize=8)
    ax3.set_ylabel("W m$^{-2}$ nm$^{-1}$ at 1 au", fontsize=8)
    ax3.tick_params(labelsize=7)
    rgb = d["irradiance_1au_rgb"]
    ax3.set_title(f"TSIS-1 HSRS (1 nm bins): total {d['total_1au']:.1f} W/m$^2$ (TSI 1360.8, +0.05%); "
                  f"Rec.709 [{rgb[0]:.1f}, {rgb[1]:.1f}, {rgb[2]:.1f}] W/m$^2$, {d['illuminance_1au_lx'] / 1000:.1f} klx",
                  fontsize=8)
    fig.savefig(sys.argv[2])


if __name__ == "__main__":
    main()
