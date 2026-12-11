#!/usr/bin/env python3
"""Engine vs libRadtran: preliminary atmosphere metrics and gallery figures.

Usage: compare.py <engine_dump_dir> [<gallery_dir>]

Reads the committed reference tables in bench/refs/public/atmosphere/ and the engine dump
written by `atmo-bench dump <dir>`. Prints one JSON object with the metrics; with a gallery
directory it also writes the figures (180 sky domes, 181 limb, 182 error chart).
"""
import json
import math
import sys
from pathlib import Path

import numpy as np

REPO = Path(__file__).resolve().parents[4]
REF = REPO / "bench/refs/public/atmosphere"
LUMA = np.array([0.2126, 0.7152, 0.0722])  # Rec.709 luminance = CIE Y for linear Rec.709
RGB_TO_XYZ = np.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]])


def uv(rgb):
    xyz = rgb @ RGB_TO_XYZ.T
    d = xyz[..., 0] + 15 * xyz[..., 1] + 3 * xyz[..., 2]
    return np.stack([4 * xyz[..., 0] / d, 9 * xyz[..., 1] / d], -1)


def scattering_angle(vza, raz, elev):
    """Angle between view (vza, raz) and sun (elevation elev, azimuth 0), degrees."""
    z, a, s = np.radians(vza)[:, None], np.radians(raz)[None, :], math.radians(90 - elev)
    c = np.cos(z) * math.cos(s) + np.sin(z) * math.sin(s) * np.cos(a)
    return np.degrees(np.arccos(np.clip(c, -1, 1)))


def dome_stats(eng, ref, vza, raz, elev, min_angle=0.0):
    ye, yr = eng @ LUMA, ref @ LUMA
    mask = (scattering_angle(vza, raz, elev) >= min_angle) & np.isfinite(yr)
    rel = (ye - yr) / yr
    duv = np.linalg.norm(uv(eng) - uv(ref), axis=-1)
    return {"lum_rel_rmse": float(np.sqrt(np.mean(rel[mask] ** 2))), "lum_rel_bias": float(np.mean(rel[mask])),
            "lum_rel_max": float(np.max(np.abs(rel[mask]))), "duv_mean": float(np.mean(duv[mask])),
            "points": int(mask.sum())}


def diffuse_irradiance(grid, vza, raz):
    """Integrate L cos(theta) over the upper hemisphere from the (vza, raz in 0..180) grid
    (mirror-symmetric in azimuth), trapezoid in theta and phi; the 89.5..90 sliver uses the
    89.5 row."""
    th = np.radians(np.array(list(vza) + [90.0]))
    ph = np.radians(np.array(raz))
    g = np.concatenate([grid, grid[-1:]], 0)
    f = g * (np.cos(th) * np.sin(th))[:, None, None]
    over_phi = 2 * np.trapezoid(f, ph, axis=1)
    return np.trapezoid(over_phi, th, axis=0)


def main():
    eng_dir = Path(sys.argv[1])
    gal = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    ref = json.loads((REF / "sky_dome_slc.json").read_text())
    limb_ref = json.loads((REF / "limb_400km.json").read_text())
    eng = json.loads((eng_dir / "engine_dome.json").read_text())
    fl = eng_dir / "engine_limb.json"
    eng_limb = json.loads(fl.read_text()) if fl.exists() else {"cut": []}
    meta = ref["meta"]
    vza, raz = np.array(meta["vza_deg"]), np.array(meta["raz_deg"])
    sun_rgb = np.array(meta["solar_toa_rgb_w_m2"])
    out = {"sky": {}, "twilight": {}, "irradiance": {}, "direct_transmittance": {}, "mystic_noise": meta.get("mystic_noise")}

    for key, entry in ref["dome"].items():
        e = float(key)
        ek = f"{e:g}"
        if ek not in eng["dome"]:
            continue
        g = np.array(eng["dome"][ek]["rgb"])
        if "disort" in entry:
            r = np.array(entry["disort"]["rgb"], dtype=float)
            out["sky"][ek] = {"all": dome_stats(g, r, vza, raz, e),
                              "outside_aureole_10deg": dome_stats(g, r, vza, raz, e, 10.0)}
        # Irradiance needs the direct beam, which `sky-bench dome` (sky pixels only) omits.
        if "disort" in entry and "direct_transmittance_lut" in eng["dome"][ek]:
            # Ground irradiance: engine diffuse from its grid; the same quadrature on the
            # DISORT grid is compared with DISORT's own edn to show the quadrature error.
            mu0 = math.sin(math.radians(e))
            t_lut = np.array(eng["dome"][ek]["direct_transmittance_lut"])
            t_cpu = np.array(eng["dome"][ek]["direct_transmittance_cpu"])
            t_ref = np.array(entry["disort"]["direct_transmittance_rgb"])
            out["direct_transmittance"][ek] = {"engine_lut": t_lut.tolist(), "engine_cpu": t_cpu.tolist(),
                                               "libradtran": t_ref.tolist(),
                                               "rel_err_lut_vs_ref": ((t_lut - t_ref) / t_ref).tolist()}
            edir_e = t_lut * sun_rgb * mu0
            edn_e = diffuse_irradiance(g, vza, raz)
            edir_r, edn_r = np.array(entry["disort"]["edir_rgb"]), np.array(entry["disort"]["edn_rgb"])
            edn_quad = diffuse_irradiance(r, vza, raz)
            # The 5 x 15 deg grid under-samples the aureole (quadrature_check_edn_rel), so the
            # diffuse part is compared quadrature to quadrature, and the total uses the
            # reference's own edn scaled by that ratio.
            edn_e_corr = edn_e * (edn_r / edn_quad)
            tot_e, tot_r = (edir_e + edn_e_corr) @ LUMA, (edir_r + edn_r) @ LUMA
            tot_rgb_rel = ((edir_e + edn_e_corr) - (edir_r + edn_r)) / (edir_r + edn_r)
            out["irradiance"][ek] = {"engine_edir_rgb": edir_e.tolist(), "engine_edn_rgb": edn_e.tolist(),
                                     "ref_edir_rgb": edir_r.tolist(), "ref_edn_rgb": edn_r.tolist(),
                                     "quadrature_check_edn_rel": float((edn_quad @ LUMA - edn_r @ LUMA) / (edn_r @ LUMA)),
                                     "total_lum_rel_err": float((tot_e - tot_r) / tot_r),
                                     "total_rgb_rel_err": tot_rgb_rel.tolist(),
                                     "diffuse_lum_rel_err": float((edn_e @ LUMA - edn_quad @ LUMA) / (edn_quad @ LUMA))}
        if "mystic" in entry:
            r = np.array(entry["mystic"]["rgb"], dtype=float)
            out["twilight"][ek] = {"all": dome_stats(g, r, vza, raz, e),
                                   "outside_aureole_10deg": dome_stats(g, r, vza, raz, e, 10.0)}
            if "disort" in entry:
                out["twilight"][ek]["disort_vs_mystic"] = dome_stats(np.array(entry["disort"]["rgb"]), r, vza, raz, e, 10.0)

    # Low rows against MYSTIC at daylight elevations (atmosphere-0009; diagnostic, not gated):
    # DISORT's diffuse field is plane-parallel, so the horizon band is checked against the
    # spherical Monte Carlo too.
    for key, entry in ref["dome"].items():
        ek = f"{float(key):g}"
        if "mystic_horizon" not in entry or ek not in eng["dome"]:
            continue
        rows = [list(vza).index(z) for z in entry["mystic_horizon"]["vza_deg"]]
        g = np.array(eng["dome"][ek]["rgb"])[rows]
        r = np.array(entry["mystic_horizon"]["rgb"], dtype=float)
        hv = vza[rows]
        band = hv >= 75
        out.setdefault("horizon_vs_mystic", {})[ek] = {
            "rows_45_to_89.5": dome_stats(g, r, hv, raz, float(key)),
            "rows_75_to_89.5": dome_stats(g[band], r[band], hv[band], raz, float(key), 10.0),
            "disort_vs_mystic_75_to_89.5": dome_stats(np.array(entry["disort"]["rgb"])[rows][band], r[band], hv[band], raz,
                                                      float(key), 10.0) if "disort" in entry else None}
    sky = [out["sky"][k]["all"] for k in out["sky"] if float(k) >= 5]
    if sky:
        out["atmosphere.sky_radiance_rmse"] = {
            "lum_rel_rmse": float(np.sqrt(np.mean([s["lum_rel_rmse"] ** 2 for s in sky]))),
            "duv_mean": float(np.mean([s["duv_mean"] for s in sky])), "elevations": [k for k in out["sky"] if float(k) >= 5]}
    tw = [out["twilight"][k]["all"] for k in out["twilight"]]
    if tw:
        out["atmosphere.twilight_radiance_rmse"] = {"lum_rel_rmse": float(np.sqrt(np.mean([s["lum_rel_rmse"] ** 2 for s in tw])))}
    irr = [out["irradiance"][k]["total_lum_rel_err"] for k in ("15", "30", "60") if k in out["irradiance"]]
    if irr:
        out["atmosphere.ground_irradiance_err"] = {"max_abs_rel": float(np.max(np.abs(irr))), "per_elev": irr}

    # Limb: relative luminance error along the cut.
    lr = {round(x["tangent_km"], 3): np.array(x["rgb"]) for x in limb_ref["limb"]}
    le = {round(x["tangent_km"], 3): np.array(x["rgb"]) for x in eng_limb["cut"]}
    hs = sorted(set(lr) & set(le))
    if hs:
        ye = np.array([le[h] @ LUMA for h in hs])
        yr = np.array([lr[h] @ LUMA for h in hs])
        rel = (ye - yr) / yr
        out["atmosphere.limb_profile_err"] = {"lum_rel_rmse": float(np.sqrt(np.mean(rel ** 2))),
                                              "lum_rel_rmse_0_32km": float(np.sqrt(np.mean(rel[np.array(hs) <= 32] ** 2))),
                                              "tangent_km": hs, "rel": rel.tolist()}
    print(json.dumps(out, indent=1))
    if gal:
        figures(gal, eng_dir, eng, ref, limb_ref, eng_limb, vza, raz)


# ---------------------------------------------------------------- figures

def tonemap(rgb, exposure):
    x = np.maximum(rgb * exposure, 0)
    x = x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14)  # Narkowicz ACES fit
    x = np.clip(x, 0, 1)
    return np.where(x <= 0.0031308, 12.92 * x, 1.055 * np.power(x, 1 / 2.4) - 0.055)


def ref_fisheye(grid, vza, raz, n):
    """Equidistant fisheye from the reference grid (bilinear in vza and |raz|)."""
    img = np.zeros((n, n, 3))
    ys, xs = np.mgrid[0:n, 0:n]
    u = (xs + 0.5) / n * 2 - 1
    v = 1 - (ys + 0.5) / n * 2
    rr = np.hypot(u, v)
    z = np.minimum(rr * 90, 89.5)
    a = np.abs(np.degrees(np.arctan2(v, u)))
    zi = np.interp(z, vza, np.arange(len(vza)))
    ai = np.interp(a, raz, np.arange(len(raz)))
    z0, a0 = np.floor(zi).astype(int), np.floor(ai).astype(int)
    z1, a1 = np.minimum(z0 + 1, len(vza) - 1), np.minimum(a0 + 1, len(raz) - 1)
    fz, fa = (zi - z0)[..., None], (ai - a0)[..., None]
    img = (grid[z0, a0] * (1 - fz) * (1 - fa) + grid[z1, a0] * fz * (1 - fa)
           + grid[z0, a1] * (1 - fz) * fa + grid[z1, a1] * fz * fa)
    img[rr > 1] = 0
    return img


def figures(gal, eng_dir, eng, ref, limb_ref, eng_limb, vza, raz):
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as plt

    gal.mkdir(parents=True, exist_ok=True)
    n = eng["fisheye_size"]
    elevs = [k for k in ref["dome"] if f"{float(k):g}" in eng["dome"]]
    fig, axes = plt.subplots(2, len(elevs), figsize=(2.3 * len(elevs), 5.0), facecolor="black")
    for j, k in enumerate(elevs):
        e = float(k)
        img = np.fromfile(eng_dir / f"dome_e{int(e):+03d}.f32", dtype=np.float32).reshape(n, n, 3)
        entry = ref["dome"][k]
        src = "disort" if (e >= 5 or "mystic" not in entry) else "mystic"
        r = np.nan_to_num(np.array(entry[src]["rgb"], dtype=float))
        rimg = ref_fisheye(r, vza, raz, n)
        # One exposure per elevation, from the reference, shared by both images.
        exposure = 0.18 / max(np.median(r @ LUMA), 1e-9)
        for i, (im, label) in enumerate(((img, "engine"), (rimg, src.upper()))):
            ax = axes[i, j]
            ax.imshow(tonemap(im, exposure))
            ax.set_axis_off()
            ax.set_title(f"sun {e:+g} deg, {label}", color="white", fontsize=8)
    fig.suptitle("Sky from the Salt Lake Valley floor (1,300 m), zenith centre, sun to the right; exposure per column from the reference",
                 color="white", fontsize=8)
    fig.tight_layout()
    fig.savefig(gal / "180-atmosphere-sky-domes.jpg", dpi=110, facecolor="black", pil_kwargs={"quality": 88})
    plt.close(fig)

    # Error chart: engine / reference luminance along three azimuths, per elevation.
    fig, axes = plt.subplots(1, 3, figsize=(11, 3.4))
    for j, a in enumerate((0.0, 90.0, 180.0)):
        ax = axes[j]
        ai = list(raz).index(a)
        for c, k in enumerate(elevs):
            e = float(k)
            entry = ref["dome"][k]
            src = "disort" if "disort" in entry and e >= 5 else "mystic"
            r = np.array(entry[src]["rgb"], dtype=float)[:, ai] @ LUMA
            g = np.array(eng["dome"][f"{e:g}"]["rgb"])[:, ai] @ LUMA
            ax.plot(vza, g / r, f"C{c}-", label=f"{e:+g} deg ({src.upper()})")
        ax.axhline(1, color="k", lw=0.5)
        ax.set_ylim(0, 2)
        ax.set_xlabel("view zenith (deg)", fontsize=8)
        ax.set_title(f"relative azimuth {a:g} deg from the sun", fontsize=8)
        ax.tick_params(labelsize=7)
    axes[0].set_ylabel("engine / libRadtran luminance", fontsize=8)
    axes[0].legend(fontsize=6)
    fig.tight_layout()
    fig.savefig(gal / "182-atmosphere-error-vs-libradtran.png", dpi=100)
    plt.close(fig)

    if not eng_limb["cut"]:
        return
    # Limb image and profile.
    w, h = eng_limb["image_size"]
    limg = np.fromfile(eng_dir / "limb.f32", dtype=np.float32).reshape(h, w, 3)
    fig = plt.figure(figsize=(10, 3.6), facecolor="white")
    ax = fig.add_axes([0.0, 0.0, 0.62, 1.0])
    ax.imshow(tonemap(limg, 0.18 / max(np.percentile(limg @ LUMA, 90), 1e-9)))
    ax.set_axis_off()
    ax.set_title("Engine: limb from 400 km, 12 deg FOV, sun 20 deg up at the tangent point, 90 deg to the side", fontsize=7)
    ax = fig.add_axes([0.70, 0.15, 0.28, 0.75])
    hs = [x["tangent_km"] for x in limb_ref["limb"]]
    yr = [np.array(x["rgb"]) @ LUMA for x in limb_ref["limb"]]
    he = [x["tangent_km"] for x in eng_limb["cut"]]
    ye = [np.array(x["rgb"]) @ LUMA for x in eng_limb["cut"]]
    ax.semilogx(yr, hs, "k.-", label="libRadtran MYSTIC")
    ax.semilogx(ye, he, "C1-", label="engine")
    ax.set_xlabel("luminance (W m-2 sr-1, Y)", fontsize=7)
    ax.set_ylabel("tangent height (km)", fontsize=7)
    ax.tick_params(labelsize=7)
    ax.legend(fontsize=7)
    fig.savefig(gal / "181-atmosphere-limb-400km.jpg", dpi=110, pil_kwargs={"quality": 88})
    plt.close(fig)


if __name__ == "__main__":
    main()
