"""data-pipeline-0008 spike: un-human the gravel pit at the Big Cottonwood Canyon mouth.

Inputs (1 m, NAVD88, UTM 12N): "today" = S4's merged tile (2023 SL County where present,
else 2020 QL1); "older" = 3DEP 2013 Wasatch L4 (same collection as UGRC's 0.5 m).

Mask: union of
  (1) epoch change |2013 - today| > 1.5 m (anything moved in ten years is human here),
  (2) a geometric detector for graded ground: very low short-wave roughness (residual of a
      local quadratic fit over 9 x 9 m below 3 cm) on ground that is not flat valley floor,
      or extreme curvature (cut and fill edges), cleaned by morphology and an area filter,
restricted to a focus box around the pit complex (the rest of the AOI is suburb and is out of
scope for this spike).

Methods:
  A  biharmonic (thin-plate) inpainting of the masked area, solved at 2 m, from the ring of
     unmasked ground around it.
  B  A plus conditional roughness: a Gaussian random field with the measured foothill spectrum
     (terrain-0007, results.json) minus its own biharmonic interpolation from the same ring,
     so it adds texture without moving the boundary.
  C  epoch splice: inside the 2013 to 2023 change area use the 2013 surface (older data as the
     guide), feathered into today's surface; then B over what remains masked.

Validation (no ground truth exists for the natural surface):
  * hold-out: copy the real mask shape onto natural foothill/mountain ground in the same tile,
    reconstruct, compare with the real lidar (RMSE, bias, roughness ratio, slope distribution);
  * 2013 truth: inpaint the 2013 to 2023 change area from today's surroundings only and compare
    with the 2013 surface there (a real, if not natural, surface);
  * plausibility in the quarry: closed depressions (sinks), roughness per octave and slope
    distribution inside the reconstruction vs a natural reference ring.
Writes results.json next to this script and figures to the gallery.
"""
import json
import sys
from pathlib import Path

import numpy as np
from scipy import ndimage as ndi
from scipy.sparse import diags, eye, kron
from scipy.sparse.linalg import spsolve

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from common import GALLERY, LIDAR_2013_1M, MERGED_1M, WORK, hillshade, read_utm_window  # noqa: E402

HERE = Path(__file__).resolve().parent
OUT = WORK / "unhuman"
AOI = (432400, 4496200, 434400, 4498200)          # 2 km x 2 km, 1 m posts
FOCUS = (432550, 4496850, 433750, 4498050)        # pit complex + canyon mouth slopes
SEED = 20261210


# ------------------------------------------------------------------ mask
def local_quadratic_residual(z, half=4):
    """RMS residual of a least-squares quadratic surface over a (2h+1)^2 window, via box filters."""
    n = 2 * half + 1
    y, x = np.mgrid[-half:half + 1, -half:half + 1].astype(float)
    basis = [np.ones_like(x), x, y, x * x, x * y, y * y]
    G = np.array([[np.sum(a * b) for b in basis] for a in basis])
    Ginv = np.linalg.inv(G)
    # correlations of z with each basis function (flip kernels for convolution)
    c = [ndi.correlate(z, b, mode="nearest") for b in basis]
    coef = np.einsum("ij,jhw->ihw", Ginv, np.array(c))
    zz = ndi.uniform_filter(z * z, n, mode="nearest") * n * n
    fit_energy = np.einsum("ihw,ihw->hw", coef, np.array(c))
    return np.sqrt(np.maximum(zz - fit_energy, 0) / (n * n))


def human_mask(today, older):
    slope = np.degrees(np.arctan(np.hypot(*np.gradient(ndi.uniform_filter(today, 5), 1.0))))
    change = np.abs(older - today) > 1.5
    change = ndi.binary_opening(change, iterations=2)
    rough = local_quadratic_residual(today)
    lap = ndi.laplace(ndi.gaussian_filter(today, 1.5))
    graded = (rough < 0.03) & (slope > 4)          # engineered planes and benches on sloping ground
    edges = np.abs(lap) > 0.35                       # cut and fill breaklines (1/m), see results for calibration
    det = ndi.binary_closing(graded | edges, iterations=3)
    det = ndi.binary_opening(det, iterations=2)
    lab, n = ndi.label(det)
    sizes = ndi.sum(det, lab, range(1, n + 1))
    det = np.isin(lab, 1 + np.flatnonzero(sizes >= 2000))  # >= 0.2 ha
    return change, det, rough, lap, slope


# ------------------------------------------------------------------ inpainting
def laplacian_2d(ny, nx):
    def d2(n):
        main = -2 * np.ones(n)
        main[0] = main[-1] = -1  # Neumann ends
        return diags([np.ones(n - 1), main, np.ones(n - 1)], [-1, 0, 1])
    return kron(eye(ny), d2(nx)) + kron(d2(ny), eye(nx))


def biharmonic_fill(z, mask):
    """Solve Lap^2 z = 0 on the masked cells with the unmasked cells fixed."""
    ny, nx = z.shape
    L = laplacian_2d(ny, nx).tocsr()
    B = (L @ L).tocsr()
    m = mask.ravel()
    zk = np.where(m, 0.0, z.ravel())
    rhs = -(B[m][:, ~m] @ zk[~m])
    x = spsolve(B[m][:, m].tocsc(), rhs)
    out = z.ravel().copy()
    out[m] = x
    return out.reshape(z.shape)


def fill_multires(z_full, mask_full, f=2, pad=8, margin=40):
    """Biharmonic fill solved on an f-times coarser grid (block means), cubic-upsampled into the mask.
    A coarse cell is unknown if any fine cell in it is masked; the fine ring next to the mask keeps data.
    Works on the mask's bounding box plus a margin."""
    ys, xs = np.nonzero(mask_full)
    y0, x0 = max(0, ys.min() - margin), max(0, xs.min() - margin)
    y1, x1 = min(z_full.shape[0], ys.max() + margin + 1), min(z_full.shape[1], xs.max() + margin + 1)
    y1, x1 = y0 + (y1 - y0) // f * f, x0 + (x1 - x0) // f * f
    z, mask = z_full[y0:y1, x0:x1], mask_full[y0:y1, x0:x1]
    ny, nx = z.shape
    zc = z.reshape(ny // f, f, nx // f, f).mean(axis=(1, 3))
    mc = mask.reshape(ny // f, f, nx // f, f).any(axis=(1, 3))
    filled_c = biharmonic_fill(zc, mc)
    yy, xx = np.mgrid[0:ny, 0:nx]
    up = ndi.map_coordinates(filled_c, [(yy + 0.5) / f - 0.5, (xx + 0.5) / f - 0.5], order=3, mode="nearest")
    out = z.copy()
    out[mask] = up[mask]
    # remove the small step at the mask edge left by the coarse solve: harmonic blend of the residual
    resid = np.where(mask, 0.0, z - up)
    ring = ndi.binary_dilation(mask, iterations=pad) & ~mask
    w = np.zeros_like(z)
    w[ring] = resid[ring]
    # diffuse the edge residual into the mask with a few Jacobi sweeps
    corr = np.zeros_like(z)
    corr[ring] = w[ring]
    for _ in range(200):
        avg = ndi.uniform_filter(corr, 3, mode="nearest")
        corr = np.where(mask, avg, corr)
    out[mask] += corr[mask]
    full = z_full.copy()
    full[y0:y1, x0:x1] = out
    return full


def grf(shape, dx, table_k, table_P, kmin, rng):
    """Gaussian random field with a radial PSD (m^4, cycles/m) interpolated from a table, for k > kmin."""
    ny, nx = shape
    K = np.hypot(*np.meshgrid(np.fft.fftfreq(nx, dx), np.fft.fftfreq(ny, dx)))
    logP = np.interp(np.log10(np.maximum(K, 1e-9)), np.log10(table_k), np.log10(table_P))
    ramp = np.clip(np.log2(np.maximum(K, 1e-12) / kmin), 0, 1)
    S = 10 ** logP * ramp
    S[0, 0] = 0
    return np.real(np.fft.ifft2(np.fft.fft2(rng.standard_normal(shape)) * np.sqrt(S) / dx))


def conditional_roughness(base, mask, table, rng, lam_max=64.0, target_rms_2_8=None):
    """Add texture inside the mask: noise minus its own boundary-conditioned fill (kriging-by-residual).
    If target_rms_2_8 is given, the noise is scaled so its 2-8 m band RMS matches it (amplitude anchored to
    the natural ground around the mask, the terrain-0007 finding)."""
    k, P = table
    noise = grf(base.shape, 1.0, k, P, 1.0 / lam_max, rng)
    if target_rms_2_8 is not None:
        noise *= target_rms_2_8 / octave_rms(noise, np.ones(mask.shape, bool), 2, 8)
    smooth_noise = fill_multires(noise, mask)
    return np.where(mask, base + (noise - smooth_noise), base)


def fill_depressions(z, mask):
    """Hydrological conditioning: raise closed depressions inside the mask to their spill level."""
    from skimage.morphology import reconstruction
    seed = z.copy()
    seed[1:-1, 1:-1] = z.max()
    filled = reconstruction(seed, z, method="erosion")
    return np.where(mask, filled, z)


def natural_ring(mask, inner=20, outer=150, exclude=None):
    ring = ndi.binary_dilation(mask, iterations=outer) & ~ndi.binary_dilation(mask, iterations=inner)
    return ring if exclude is None else ring & ~exclude


def method_b(z_a, mask, ring_src, ring, rng):
    """B = A + roughness (class by the ring's median slope, amplitude from the ring's 2-8 m band) + depression fill."""
    s_med = slope_hist(ring_src, ring)["median"]
    cls = "valley_floor" if s_med < 2 else "alluvial_fan" if s_med < 8 else "foothill" if s_med < 26 else "steep_mountain"
    rough = conditional_roughness(z_a, mask, class_table(cls), rng, target_rms_2_8=octave_rms(ring_src, ring, 2, 8))
    return fill_depressions(rough, mask), cls


# ------------------------------------------------------------------ metrics
def sinks(z, mask):
    """Closed depressions inside mask: cells lower than the priority-flood filled surface by > 0.5 m."""
    from skimage.morphology import reconstruction  # optional dependency; installed with the study venv
    seed = z.copy()
    seed[1:-1, 1:-1] = z.max()
    filled = reconstruction(seed, z, method="erosion")
    d = (filled - z) > 0.5
    return {"area_ha": float((d & mask).sum() / 1e4), "volume_m3": float(np.sum((filled - z)[d & mask]))}


def octave_rms(z, mask, lo, hi):
    """RMS of band-passed height (difference of Gaussians, sigma ~ wavelength/4) over masked cells."""
    b = ndi.gaussian_filter(z, lo / 4) - ndi.gaussian_filter(z, hi / 4)
    return float(np.sqrt(np.mean(b[mask] ** 2)))


def slope_hist(z, mask):
    s = np.degrees(np.arctan(np.hypot(*np.gradient(z, 1.0))))[mask]
    return {"median": float(np.median(s)), "p90": float(np.percentile(s, 90)), "frac_lt_3": float((s < 3).mean())}


def compare(rec, truth, mask):
    d = (rec - truth)[mask]
    return {"rmse_m": float(np.sqrt(np.mean(d**2))), "bias_m": float(np.mean(d)), "p95_abs_m": float(np.percentile(np.abs(d), 95)),
            "rough_ratio_2_8m": octave_rms(rec, mask, 2, 8) / octave_rms(truth, mask, 2, 8),
            "rough_ratio_8_32m": octave_rms(rec, mask, 8, 32) / octave_rms(truth, mask, 8, 32),
            "slope_med_rec": slope_hist(rec, mask)["median"], "slope_med_truth": slope_hist(truth, mask)["median"]}


def class_table(cls):
    """Mean measured spectrum (k, P) of a class from terrain-0007, 0.5 m windows."""
    spec = json.loads((WORK / "roughness/spectra.json").read_text())["windows"]
    ws = [v for v in spec.values() if v["cls"] == cls and v["dx"] == 0.5]
    k = np.array(ws[0]["k"])
    P = np.exp(np.mean([np.log(np.interp(k, w["k"], w["P"])) for w in ws], axis=0))
    return k, P


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    rng = np.random.default_rng(SEED)
    today, tr = read_utm_window(str(MERGED_1M), *AOI)
    older, _ = read_utm_window(str(LIDAR_2013_1M), *AOI)
    older = np.where(np.isnan(older), today, older)
    ny, nx = today.shape
    E = AOI[0] + np.arange(nx) + 0.5
    N = AOI[3] - np.arange(ny) - 0.5
    focus = (E[None, :] >= FOCUS[0]) & (E[None, :] < FOCUS[2]) & (N[:, None] >= FOCUS[1]) & (N[:, None] < FOCUS[3])
    change, det, rough, lap, slope = human_mask(today, older)
    mask = ndi.binary_dilation((change | det) & focus, iterations=6) & focus
    mask = ndi.binary_fill_holes(mask)
    res = {"aoi": AOI, "focus": FOCUS, "mask_ha": float(mask.sum() / 1e4), "change_ha": float((change & focus).sum() / 1e4),
           "detector_ha": float((det & focus).sum() / 1e4),
           "detector_recall_on_change": float((det & change & focus).sum() / max(1, (change & focus).sum())),
           "max_dig_2013_2023_m": float(np.max((older - today)[focus])), "max_fill_2013_2023_m": float(np.max((today - older)[focus]))}
    print({k: v for k, v in res.items() if not isinstance(v, tuple)})

    # natural reference ring: sloping ground 20-150 m outside the mask, away from anything flagged
    ring = natural_ring(mask, exclude=ndi.binary_dilation(change | det, iterations=6)) & (slope > 8)
    rec_a = fill_multires(today, mask)
    rec_b, res["roughness_class_used"] = method_b(rec_a, mask, today, ring, rng)
    # C: splice 2013 where changed since 2013, feathered over 10 m, then B on the rest
    chg = ndi.binary_dilation(change & focus, iterations=3)
    wgt = np.clip(ndi.distance_transform_edt(chg) / 10.0, 0, 1)
    spliced = today * (1 - wgt) + older * wgt
    mask_c = mask & ~ndi.binary_erosion(chg, iterations=10)
    rec_c, _ = method_b(fill_multires(spliced, mask_c), mask_c, today, ring, rng)
    np.savez_compressed(OUT / "quarry_recon.npz", today=today.astype(np.float32), older=older.astype(np.float32),
                        a=rec_a.astype(np.float32), b=rec_b.astype(np.float32), c=rec_c.astype(np.float32), mask=mask, change=change, det=det)

    res["plausibility"] = {}
    for name, z in (("today", today), ("A_biharmonic", rec_a), ("B_bih_plus_roughness", rec_b), ("C_epoch_splice", rec_c)):
        res["plausibility"][name] = {"sinks": sinks(z, mask), "rms_2_8m": octave_rms(z, mask, 2, 8), "rms_8_32m": octave_rms(z, mask, 8, 32),
                                     "slope": slope_hist(z, mask)}
    res["plausibility"]["natural_ring"] = {"rms_2_8m": octave_rms(today, ring, 2, 8), "rms_8_32m": octave_rms(today, ring, 8, 32),
                                           "slope": slope_hist(today, ring)}
    res["volume_added_m3"] = {n: float(np.sum((z - today)[mask])) for n, z in (("A", rec_a), ("B", rec_b), ("C", rec_c))}

    # validation 1: 2013 truth inside the recent-change area, reconstructed from today's surroundings only
    chg_core = ndi.binary_dilation(change & focus, iterations=6)
    t13_a = fill_multires(today, chg_core)
    t13_b, _ = method_b(t13_a, chg_core, today, ring, rng)
    res["truth_2013"] = {"area_ha": float(chg_core.sum() / 1e4), "A": compare(t13_a, older, chg_core), "B": compare(t13_b, older, chg_core)}

    # validation 2: hold-out on natural ground, same mask shape shifted onto natural slopes of tile x43y450
    hold = []
    ys, xs = np.nonzero(mask)
    cy, cx = int(ys.mean()), int(xs.mean())
    shape_mask = mask[ys.min():ys.max() + 1, xs.min():xs.max() + 1]
    for (e_c, n_c) in ((435300, 4497700), (436200, 4496600), (437400, 4498400), (436800, 4492600), (438000, 4491300), (435600, 4491800)):
        h, w = shape_mask.shape
        b = (e_c - w // 2 - 200, n_c - h // 2 - 200, e_c - w // 2 - 200 + w + 400, n_c - h // 2 - 200 + h + 400)
        zt, _ = read_utm_window(str(MERGED_1M), *b)
        if np.isnan(zt).any():
            continue
        m = np.zeros_like(zt, bool)
        m[200:200 + h, 200:200 + w] = shape_mask
        ra = fill_multires(zt, m)
        rb, _ = method_b(ra, m, zt, natural_ring(m, outer=120), rng)
        hold.append({"centre": (e_c, n_c), "slope_med": slope_hist(zt, m)["median"], "A": compare(ra, zt, m), "B": compare(rb, zt, m),
                     "sinks_truth": sinks(zt, m), "sinks_A": sinks(ra, m), "sinks_B": sinks(rb, m)})
        print("holdout", e_c, n_c, round(hold[-1]["A"]["rmse_m"], 2), round(hold[-1]["B"]["rmse_m"], 2))
        if len(hold) == 1:
            np.savez_compressed(OUT / "holdout0.npz", truth=zt.astype(np.float32), a=ra.astype(np.float32), b=rb.astype(np.float32), mask=m)
    res["holdout"] = hold
    res["detector_false_positive_natural"] = detector_fp()
    (HERE / "results.json").write_text(json.dumps(res, indent=1))
    figures(today, older, rec_a, rec_b, rec_c, mask, change, det)


def detector_fp():
    """Fraction of natural ground (terrain-0007 windows, 0.5 m block-averaged to 1 m) that the geometric detector flags."""
    import rasterio
    from common import RAW
    sel = json.loads((HERE.parent / "roughness/windows.json").read_text())
    out = {}
    for c, v in sel.items():
        fr = []
        for w in v["ordered"]:
            p = RAW / f"ugrc_wasatch_2013_0p5m/{c}_{w['e_km']}_{w['n_km']}.tif"
            if len(fr) >= 4 or not p.exists():
                continue
            with rasterio.open(p) as src:
                z = src.read(1).astype(np.float64)
            if np.isnan(z).mean() >= 0.01:
                continue
            z = np.where(np.isnan(z), np.nanmedian(z), z).reshape(1000, 2, 1000, 2).mean(axis=(1, 3))
            _, det, *_ = human_mask(z, z)
            fr.append(float(det[20:-20, 20:-20].mean()))
        if fr:
            out[c] = {"mean": float(np.mean(fr)), "max": float(np.max(fr)), "n": len(fr)}
    print("detector false positives on natural windows", out)
    return out


def figures(today, older, a, b, c, mask, change, det):
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as plt

    sl = (slice(150, 2000 - 150), slice(50, 1500))  # crop around the focus box
    fig, ax = plt.subplots(2, 3, figsize=(15, 10.4), dpi=72)
    panels = [(older, "2013 lidar (older epoch)"), (today, "today (2023/2020 lidar)"), (None, "mask: change 2013-2023 (red), detector (blue)"),
              (a, "A: biharmonic inpaint"), (b, "B: A + measured roughness, sinks filled"), (c, "C: 2013 splice + B")]
    for axi, (z, t) in zip(ax.ravel(), panels):
        if z is None:
            axi.imshow(hillshade(today)[sl], cmap="gray", vmin=0, vmax=1)
            ov = np.zeros(today.shape + (4,))
            ov[det] = (0.1, 0.3, 1, 0.45)
            ov[change] = (1, 0.1, 0.1, 0.55)
            axi.imshow(ov[sl])
            axi.contour(mask[sl], [0.5], colors="yellow", linewidths=0.8)
        else:
            axi.imshow(hillshade(z)[sl], cmap="gray", vmin=0, vmax=1)
        axi.set_title(t)
        axi.set_xticks([])
        axi.set_yticks([])
    fig.suptitle("Un-humaning the gravel pit at the Big Cottonwood Canyon mouth (1 m hillshades, about 1.45 x 1.7 km)")
    fig.tight_layout()
    p = GALLERY / "150-data-unhuman-quarry.png"
    fig.savefig(p, dpi=72)
    print("wrote", p, p.stat().st_size)

    h = np.load(OUT / "holdout0.npz")
    fig, ax = plt.subplots(1, 3, figsize=(15, 5.6), dpi=72)
    for axi, z, t in zip(ax, (h["truth"], h["a"], h["b"]), ("real natural slope (hidden from the methods)", "A: biharmonic inpaint", "B: A + roughness + sink fill")):
        axi.imshow(hillshade(z.astype(np.float64)), cmap="gray", vmin=0, vmax=1)
        axi.contour(h["mask"], [0.5], colors="yellow", linewidths=0.8)
        axi.set_title(t)
        axi.set_xticks([])
        axi.set_yticks([])
    fig.suptitle("Hold-out test: the quarry mask copied onto natural ground 2 km east (E 435.3 km, N 4497.7 km) and reconstructed")
    fig.tight_layout()
    p = GALLERY / "150-data-unhuman-holdout.png"
    fig.savefig(p, dpi=72)
    print("wrote", p, p.stat().st_size)


if __name__ == "__main__":
    main()
