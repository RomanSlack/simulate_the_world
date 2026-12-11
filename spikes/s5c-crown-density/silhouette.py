"""Silhouette, gap-fraction and image statistics shared by reference photos and renders.

Every mask is first normalised to a tree height of H = 512 px (top of the crown to the
base), so that photos of different resolution and renders compare at the same scale. A
pixel is "tree" when it is at least half covered (renders: fraction of hit samples;
photos: darker than the sky by Otsu's threshold on luminance inside the crop).

Evaluation only. Reference photos are never textures and never leave $STW_DATA.
"""

import numpy as np
from scipy import ndimage

H = 512
BINS = 10  # height bins for the width profile and gap fraction


def resize_rows(img, top, base, H=H):
    """Crop rows [top, base] (top < base, image row 0 at the top) and rescale so that
    base - top spans H rows; columns scale by the same factor (area averaging)."""
    from PIL import Image

    s = H / float(base - top)
    h, w = img.shape
    pil = Image.fromarray((np.clip(img, 0, 1) * 255).astype(np.uint8))
    nw, nh = max(1, int(round(w * s))), max(1, int(round(h * s)))
    pil = pil.resize((nw, nh), Image.BOX)
    a = np.asarray(pil).astype(np.float64) / 255.0
    t = int(round(top * s))
    return a[t : t + H]


def keep_main(mask):
    """Keep connected components that touch the central stem column band."""
    lab, n = ndimage.label(mask, structure=np.ones((3, 3)))
    if n == 0:
        return mask
    h, w = mask.shape
    cols = np.nonzero(mask.any(0))[0]
    cx = int(np.median(np.nonzero(mask)[1])) if mask.any() else w // 2
    band = lab[:, max(0, cx - 6) : cx + 7]
    ids = np.unique(band[band > 0])
    if len(ids) == 0:
        sizes = ndimage.sum(mask, lab, range(1, n + 1))
        ids = [int(np.argmax(sizes)) + 1]
    return np.isin(lab, ids)


def stats(mask, clean=(0.0, 1.0)):
    """mask: bool array, H rows, row 0 = tree top, row H-1 = base. Returns a dict.

    clean = (lo, hi): range of relative height (0 base, 1 top) where the crown is seen
    against clean sky (S5c). Height bins outside it are NaN; whole-tree metrics (width,
    centroid, fill, boundary, spectrum) are NaN unless the whole crown is clean."""
    full = clean[0] <= 0.05 and clean[1] >= 0.99
    h, w = mask.shape
    rows = np.arange(h)
    rel = 1.0 - (rows + 0.5) / h  # 0 at base, 1 at top
    # Envelope per row from tree pixels, smoothed over +-3 rows.
    left = np.full(h, np.inf)
    right = np.full(h, -np.inf)
    for r in range(h):
        c = np.nonzero(mask[r])[0]
        if len(c):
            left[r], right[r] = c[0], c[-1]
    L = ndimage.minimum_filter1d(np.where(np.isfinite(left), left, 1e9), 7)
    R = ndimage.maximum_filter1d(np.where(np.isfinite(right), right, -1e9), 7)
    valid = R >= L
    width = np.where(valid, R - L + 1, 0.0)
    out = {}
    # Exclude the bottom 3% (ground, grass, branches lying on the ground).
    use = rel >= 0.03
    out["crown_wh"] = float(width[use].max() / h)
    prof = []
    gaps = []
    for b in range(BINS):
        sel = use & (rel >= b / BINS) & (rel < (b + 1) / BINS) & valid
        if not sel.any() or b / BINS < clean[0] - 1e-9 or (b + 1) / BINS > clean[1] + 1e-9:
            prof.append(0.0 if full else np.nan)
            gaps.append(np.nan)
            continue
        prof.append(float(np.median(width[sel]) / h))
        tot = 0
        tree = 0
        for r in np.nonzero(sel)[0]:
            lo, hi = int(L[r]), int(R[r])
            tot += hi - lo + 1
            tree += int(mask[r, lo : hi + 1].sum())
        gaps.append(1.0 - tree / max(tot, 1))
    out["width_profile"] = prof
    out["gap_profile"] = gaps
    g = np.array(gaps)
    third = BINS // 3

    def nm(x):
        return float(np.nanmean(x)) if np.isfinite(x).any() else np.nan

    out["gap_lower"] = nm(g[: third + 1])
    out["gap_mid"] = nm(g[third + 1 : 2 * third + 1])
    out["gap_upper"] = nm(g[2 * third + 1 :])
    # Centroid height of the crown silhouette (shape: conical vs columnar).
    ys, xs = np.nonzero(mask & use[:, None])
    out["area_centroid_rel"] = float(np.mean(1.0 - (ys + 0.5) / h)) if len(ys) else 0.0
    out["fill_ratio"] = float(mask[use].sum() / max(width[use].sum(), 1))
    # Boundary box-counting dimension.
    edge = mask & ~ndimage.binary_erosion(mask)
    sizes = [2, 4, 8, 16, 32]
    counts = []
    for s in sizes:
        hh, ww = (h // s) * s, (w // s) * s
        e = edge[:hh, :ww].reshape(hh // s, s, ww // s, s).any(axis=(1, 3))
        counts.append(max(int(e.sum()), 1))
    out["boundary_dim"] = float(-np.polyfit(np.log(sizes), np.log(counts), 1)[0])
    # Radially averaged power spectrum slope of the mask inside the crown box.
    cols = np.nonzero(mask.any(0))[0]
    if len(cols) > 8:
        crop = mask[:, cols[0] : cols[-1] + 1].astype(np.float64)
        crop = crop - crop.mean()
        F = np.abs(np.fft.fftshift(np.fft.fft2(crop, s=(512, 512)))) ** 2
        yy, xx = np.indices(F.shape)
        rr = np.hypot(yy - 256, xx - 256).astype(int)
        radial = np.bincount(rr.ravel(), F.ravel()) / np.maximum(np.bincount(rr.ravel()), 1)
        k = np.arange(8, 128)
        out["spectrum_slope"] = float(np.polyfit(np.log(k), np.log(radial[k] + 1e-12), 1)[0])
    else:
        out["spectrum_slope"] = 0.0
    if not full:
        for k in ("crown_wh", "area_centroid_rel", "fill_ratio", "boundary_dim", "spectrum_slope"):
            out[k] = np.nan
    return out


def render_mask(cov, size_px=512):
    """Coverage image from `s5b measure` (u8, 0..255). The render covers 1.08 x tree
    height, base 2% of the height above the bottom edge (render.rs)."""
    c = cov.astype(np.float64) / 255.0
    n = c.shape[0]
    px = 1.08 / n  # tree heights per pixel
    base_row = n - 1 - 0.02 / px
    top_row = n - 1 - 1.02 / px
    a = resize_rows(c, top_row, base_row)
    return keep_main(a >= 0.5)


def photo_mask(rgb, ann):
    """rgb float array (h, w, 3) in 0..1; ann from the manifest. Tree = darker than the
    sky by Otsu's threshold of luminance inside the annotated crop."""
    from skimage.filters import threshold_otsu

    top = ann["top_xy"][1]
    base = ann["base_xy"][1]
    hgt = base - top
    x0 = int(max(0, ann["left_x"] - 0.08 * hgt))
    x1 = int(min(rgb.shape[1], ann["right_x"] + 0.08 * hgt))
    y0 = int(max(0, top - 0.03 * hgt))
    y1 = int(min(rgb.shape[0], base + 0.01 * hgt))
    crop = rgb[y0:y1, x0:x1]
    lum = 0.2126 * crop[..., 0] + 0.7152 * crop[..., 1] + 0.0722 * crop[..., 2]
    thr = threshold_otsu(lum)
    # Blue-dominant pixels are sky however dark (deep blue zenith sky); conifer foliage
    # and bark are green, grey or brown.
    r, g, b = crop[..., 0], crop[..., 1], crop[..., 2]
    sky_blue = (b > 1.08 * np.maximum(r, g)) & (lum > 0.12)
    tree = ((lum < thr) & ~sky_blue).astype(np.float64)
    # Neighbouring trees beyond the annotated crown extent are not this tree.
    lx = int(ann["left_x"] - 0.03 * hgt) - x0
    rx = int(ann["right_x"] + 0.03 * hgt) - x0
    tree[:, : max(lx, 0)] = 0
    tree[:, max(rx, 0) :] = 0
    a = resize_rows(tree, top - y0, base - y0)
    return keep_main(a >= 0.5), float(thr)
