"""Fuse stage (data-pipeline-0006): shift and bias recovery, epoch-change exclusion, feathered
blend, on synthetic surfaces; plus the quick real-data run when the 3DEP tiles are present."""
import numpy as np
import pytest
from scipy import ndimage

from pipeline import STW
from pipeline.fuse import (WC_BUILT, apply_shift, bias_field, change_mask, composite,
                           estimate_shift, robust, stable_mask)


def terrain(n=800, seed=1):
    rng = np.random.default_rng(seed)
    z = ndimage.gaussian_filter(rng.normal(size=(n, n)), 12) * 400.0      # hills, 1 m samples
    y, x = np.mgrid[0:n, 0:n]
    flat = (x > 500) & (y < 400)                                          # a flat "town"
    z[flat] = 1500.0 + 0.01 * x[flat]
    return (z + 1500.0 * ~flat).astype(np.float32), flat


def test_shift_and_varying_bias_recovered():
    z, flat = terrain()
    n = z.shape[0]
    y, x = np.mgrid[0:n, 0:n]
    bias = (-0.10 - 0.04 * y / n).astype(np.float32)          # 4 cm north-south tilt
    true_u = (0.45, -0.30)                                     # east, north metres
    # older(x) = newer(x - u) - bias  => older(x + u) + bias = newer(x)
    older = apply_shift(z, -true_u[0], -true_u[1]) - bias
    ue, un, dz, sig, ns = estimate_shift(z, older)
    assert abs(ue - true_u[0]) < 0.03 and abs(un - true_u[1]) < 0.03, (ue, un)
    zs = apply_shift(older, ue, un)
    wc = np.where(flat, WC_BUILT, 30).astype(np.uint8)
    st = stable_mask(z, zs, wc)
    field, info = bias_field(z - zs, st, bin_px=50, sigma_bins=2.0)
    inner = flat[40:-40, 40:-40] & np.isfinite(zs[40:-40, 40:-40])
    resid = (z - zs - field)[40:-40, 40:-40][inner]
    assert abs(np.median(resid)) < 0.005
    assert np.percentile(np.abs(resid), 90) < 0.02


def test_epoch_change_excluded_from_bias():
    z, flat = terrain(seed=2)
    older = z + 0.11
    older[100:200, 600:700] -= 40.0                 # a pit dug into the town between epochs
    d = z - older
    ch = change_mask(d - np.median(d))
    assert ch[100:200, 600:700].all()
    assert ch.sum() < 1.2 * 100 * 100 + 4 * 100 * 4 * 2
    wc = np.where(flat, WC_BUILT, 30).astype(np.uint8)
    st = stable_mask(z, older, wc, ch)
    assert not (st & ch).any()
    m, _, _ = robust(d[st])
    assert abs(m + 0.11) < 1e-4


def test_feathered_composite_has_no_step():
    n = 200
    old = np.full((n, n), 100.0, np.float32)
    new = np.full((n, n), 100.10, np.float32)
    new[:, :80] = np.nan                            # newer collection covers the east part
    fused, source = composite([old, new], width=16)
    row = fused[100]
    assert np.allclose(row[:80], 100.0)
    assert np.allclose(row[96:], 100.10)            # newest wins 16 samples inside its edge
    assert np.abs(np.diff(row)).max() <= 0.10 / 16 + 1e-5
    assert (source[100, :80] == 0).all() and (source[100, 120:] == 1).all()


@pytest.mark.skipif(not (STW / "raw/usgs_3dep_1m/USGS_1M_12_x43y450_UT_2023SaltLakeCo_C24.tif").exists(),
                    reason="3DEP tiles not under $STW_DATA")
def test_quick_real_tile_seam():
    from pipeline.fuse import lidar
    res = lidar.run(quick=True)
    assert res["seam_step_before_m"] > 0.05
    assert res["pipeline/seam_step_m"] <= 0.02
    assert res["bias_table"]["2013"]["epoch_change_ha"] >= 0
