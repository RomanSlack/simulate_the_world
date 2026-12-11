"""Fuse stage: overlapping elevation collections into one surface (pipeline/README.md, Fuse;
task data-pipeline-0006).

Pure array functions, no I/O (the tile-specific driver is `pipeline.fuse.lidar`). All arrays
share one grid (rows north to south, 1 sample = `px` metres); NaN is no data.

Model. For every collection k except the anchor (the newest), the corrected surface is

    z_k'(x) = z_k(x + u_k) + c_k(x)

u_k a constant horizontal shift (estimated from slopes, `estimate_shift`) and c_k a smooth
vertical correction field: robust medians of (reference - z_k) on stable ground in bins,
spread by normalized Gaussian convolution and pulled towards the collection's global median
where there are no bins nearby (`bias_field`). A constant bias was not enough on tile x43y450:
2023 minus 2020 on pavement is -0.138 m at Big Cottonwood and -0.103 m at Little Cottonwood,
5 km apart (pipeline/experiments.jsonl).

Stable ground: valid in both, slope under 10 deg in both, not water, not in the epoch-change
mask, and within a robust band of the median difference (outliers are vegetation, construction
or classification differences, not bias). Pavement (land cover "built") is the scored subset.

Blend: newest wins; each newer collection is composited over the older ones with weight
min(1, d / width), d the distance in samples to its own no-data edge, so the transition is a
ramp of `width` samples (16, pipeline/README.md) instead of a step, and nothing is extrapolated.
"""
import numpy as np
from scipy import ndimage

NMAD_K = 1.4826
WC_BUILT, WC_WATER = 50, 80          # ESA WorldCover 2021 classes


def robust(d):
    """(median, NMAD, n) of the finite values of d."""
    d = np.asarray(d, dtype=np.float64)
    d = d[np.isfinite(d)]
    if d.size == 0:
        return float("nan"), float("nan"), 0
    m = float(np.median(d))
    return m, float(NMAD_K * np.median(np.abs(d - m))), int(d.size)


def slope_deg(z, px=1.0):
    gy, gx = np.gradient(z, px)
    return np.degrees(np.arctan(np.hypot(gx, gy)))


def estimate_shift(ref, z, px=1.0, slope_range=(3.0, 35.0), max_n=3_000_000, seed=0, max_dev=1.0):
    """Constant horizontal shift u (east, north metres) and offset dz such that
    z(x + u) + dz ~ ref(x), by robust least squares on d = ref - z ~ dz + grad(z) . u over
    moderately sloped samples within max_dev of the median difference (iteratively trimmed at
3 NMAD). Returns (ue, un, dz, nmad, n)."""
    d = ref - z
    ok = np.isfinite(d)
    zm = np.where(ok, 0.5 * (ref + z), np.nan)
    gy, gx = np.gradient(zm, px)          # gy: per metre towards the south (row axis)
    s = np.degrees(np.arctan(np.hypot(gx, gy)))
    med = np.nanmedian(d[ok])
    sel = ok & np.isfinite(s) & (s > slope_range[0]) & (s < slope_range[1]) & (np.abs(d - med) < max_dev)
    idx = np.flatnonzero(sel)
    if idx.size < 1000:
        return 0.0, 0.0, float(med), float("nan"), int(idx.size)
    if idx.size > max_n:
        idx = np.sort(np.random.default_rng(seed).choice(idx, max_n, replace=False))
    # z(x + u) ~ z(x) + gx ue - gy un  (row axis points south)
    X = np.stack([np.ones(idx.size), gx.ravel()[idx], -gy.ravel()[idx]], 1)
    y = d.ravel()[idx]
    for _ in range(6):
        coef, *_ = np.linalg.lstsq(X, y, rcond=None)
        r = y - X @ coef
        sig = NMAD_K * np.median(np.abs(r))
        keep = np.abs(r) < 3 * sig
        X, y = X[keep], y[keep]
    return float(coef[1]), float(coef[2]), float(coef[0]), float(sig), int(y.size)


def apply_shift(z, ue, un, px=1.0):
    """z sampled at x + u (bilinear); NaN where any of the four posts is NaN or outside."""
    if ue == 0 and un == 0:
        return z
    dc, dr = ue / px, -un / px
    valid = np.isfinite(z)
    zf = np.where(valid, z, 0.0).astype(np.float64)
    out = ndimage.shift(zf, (-dr, -dc), order=1, mode="constant", cval=np.nan, prefilter=False)
    v = ndimage.shift(valid.astype(np.float32), (-dr, -dc), order=1, mode="constant", cval=0.0, prefilter=False)
    out[v < 0.999] = np.nan
    return out.astype(np.float32)


def stable_mask(ref, z, landcover=None, change=None, max_slope=10.0, band=(4.0, 0.25), px=1.0):
    """Samples usable for bias estimation (see module docstring). `band` = (k, floor): keep
    |d - median| <= max(k NMAD, floor)."""
    d = ref - z
    ok = np.isfinite(d)
    ok &= slope_deg(ref, px) < max_slope
    ok &= slope_deg(z, px) < max_slope
    if landcover is not None:
        ok &= landcover != WC_WATER
    if change is not None:
        ok &= ~change
    if not ok.any():
        return ok
    m, s, _ = robust(d[ok])
    return ok & (np.abs(d - m) <= max(band[0] * s, band[1]))


def bin_medians(d, mask, bin_px, min_n=50):
    """Median of d over `mask` in square bins of bin_px samples. Returns (med, count) arrays of
    shape ceil(shape / bin_px); bins with fewer than min_n samples are NaN with their count."""
    H, W = d.shape
    nb = (-(-H // bin_px), -(-W // bin_px))
    r, c = np.nonzero(mask)
    b = (r // bin_px) * nb[1] + (c // bin_px)
    v = d[r, c].astype(np.float64)
    o = np.argsort(b, kind="stable")
    b, v = b[o], v[o]
    med = np.full(nb[0] * nb[1], np.nan)
    cnt = np.zeros(nb[0] * nb[1], dtype=np.int64)
    if b.size:
        u, start, counts = np.unique(b, return_index=True, return_counts=True)
        for ub, s0, n in zip(u, start, counts):
            cnt[ub] = n
            if n >= min_n:
                med[ub] = np.median(v[s0:s0 + n])
    return med.reshape(nb), cnt.reshape(nb)


def bias_field(d, mask, shape=None, bin_px=100, sigma_bins=3.0, prior_weight=0.05, min_n=50):
    """Smooth correction field c(x) with ref ~ z + c on stable ground.

    Bin medians (bin_px samples) are spread by normalized Gaussian convolution (sigma in bins,
    weight per bin sqrt(n)), and the global median g enters every bin with weight prior_weight
    times the mean bin weight, so far from any stable ground c -> g. Returns (field at full
    resolution as float32, info dict). Bilinear upsampling from bin centres."""
    shape = d.shape if shape is None else shape
    g, gs, gn = robust(d[mask])
    med, cnt = bin_medians(d, mask, bin_px, min_n)
    w = np.where(np.isfinite(med), np.sqrt(cnt), 0.0)
    wm = np.where(w > 0, med, 0.0)
    num = ndimage.gaussian_filter(w * wm, sigma_bins, mode="constant")
    den = ndimage.gaussian_filter(w, sigma_bins, mode="constant")
    lam = prior_weight * (w[w > 0].mean() if (w > 0).any() else 1.0)
    coarse = (num + lam * g) / (den + lam)
    full = upsample_bins(coarse, bin_px, shape)
    info = {"global_median_m": g, "global_nmad_m": gs, "n_stable": gn,
            "bins_used": int((w > 0).sum()), "bin_m": bin_px, "sigma_bins": sigma_bins,
            "prior_weight": prior_weight,
            "field_min_m": float(coarse.min()), "field_max_m": float(coarse.max())}
    return full, info


def upsample_bins(coarse, bin_px, shape):
    """Bilinear from bin centres to every sample (edge bins extend flat)."""
    H, W = shape
    rc = (np.arange(H) + 0.5) / bin_px - 0.5
    cc = (np.arange(W) + 0.5) / bin_px - 0.5
    rc = np.clip(rc, 0, coarse.shape[0] - 1)
    cc = np.clip(cc, 0, coarse.shape[1] - 1)
    r0 = np.minimum(np.floor(rc).astype(np.int64), coarse.shape[0] - 2) if coarse.shape[0] > 1 else np.zeros(H, np.int64)
    c0 = np.minimum(np.floor(cc).astype(np.int64), coarse.shape[1] - 2) if coarse.shape[1] > 1 else np.zeros(W, np.int64)
    tr = (rc - r0)[:, None] if coarse.shape[0] > 1 else np.zeros((H, 1))
    tc = (cc - c0)[None, :] if coarse.shape[1] > 1 else np.zeros((1, W))
    r1 = np.minimum(r0 + 1, coarse.shape[0] - 1)
    c1 = np.minimum(c0 + 1, coarse.shape[1] - 1)
    out = np.empty((H, W), dtype=np.float32)
    for a in range(0, H, 2048):       # row blocks keep the temporaries small
        sl = slice(a, min(H, a + 2048))
        R0, R1, T = r0[sl][:, None], r1[sl][:, None], tr[sl] if coarse.shape[0] > 1 else tr
        top = coarse[R0, c0[None, :]] * (1 - tc) + coarse[R0, c1[None, :]] * tc
        bot = coarse[R1, c0[None, :]] * (1 - tc) + coarse[R1, c1[None, :]] * tc
        out[sl] = top * (1 - T) + bot * T
    return out


def change_mask(d, threshold=1.5, min_px=50, dilate_px=3):
    """Epoch change: |d| > threshold (d = newer - older after bias correction), connected
    components under min_px samples dropped (noise, bridges), then dilated by dilate_px."""
    m = np.abs(d) > threshold
    m &= np.isfinite(d)
    if not m.any():
        return m
    lab, n = ndimage.label(m)
    sizes = np.bincount(lab.ravel())
    keep = sizes >= min_px
    keep[0] = False
    m = keep[lab]
    if dilate_px > 0:
        m = ndimage.binary_dilation(m, iterations=dilate_px)
    return m


def feather_alpha(valid, width):
    """Weight of a newer collection: distance (samples) to its nearest no-data sample / width,
    clipped to [0, 1]; 0 where it has no data. The array border is not a data edge."""
    if valid.all():
        return np.ones(valid.shape, dtype=np.float32)
    d = ndimage.distance_transform_edt(valid)
    return np.clip(d / float(width), 0.0, 1.0).astype(np.float32) * valid


def composite(surfaces, width=16):
    """Newest-wins feathered blend. surfaces: corrected arrays ordered oldest to newest.
    Returns (fused, source) with source = index of the collection holding the largest weight
    (u8, 255 = no data)."""
    fused = np.full(surfaces[0].shape, np.nan, dtype=np.float32)
    wmax = np.zeros(fused.shape, dtype=np.float32)
    source = np.full(fused.shape, 255, dtype=np.uint8)
    weights = []
    for k, z in enumerate(surfaces):
        valid = np.isfinite(z)
        a = feather_alpha(valid, width)
        a[valid & np.isnan(fused)] = 1.0        # nothing older underneath: take it whole
        # older weights shrink by (1 - a)
        weights = [w * (1.0 - a) for w in weights]
        weights.append(a)
        fused = np.where(valid, a * z + (1.0 - a) * np.nan_to_num(fused), fused).astype(np.float32)
    for k, w in enumerate(weights):
        better = w > wmax
        source[better] = k
        wmax = np.maximum(wmax, w)
    return fused, source
