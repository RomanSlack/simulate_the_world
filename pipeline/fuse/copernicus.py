"""Copernicus GLO-30 horizontal shift and vertical bias against the fused lidar of tile x43y450
(task data-pipeline-0006; S4 measured about +1.75 m E, +0.5 N, +1.05 m up in ITRF2014@2013.5).

    python -I pipeline/run.py fuse.copernicus        (after fuse.lidar)

Both surfaces are compared in the world frame (ITRF2020 @ 2020.0, ellipsoidal) on a 10 m grid:
the lidar is box-averaged over 31 x 31 m (about one Copernicus post) and taken to the world frame
through pipeline.normalize; Copernicus is sampled by the tiler's own source class. Copernicus is
a surface model, so only open land cover (WorldCover grass, cropland, bare) outside the
epoch-change mask is used. Shift: the same trimmed gradient regression as the lidar collections
(slopes 5 to 35 deg); bias: median on flat open ground (under 5 deg) after the shift. Scored by
fitting on one half of the tile and testing on the other (north/south, both ways).

Writes $STW_DATA/derived/fuse/x43y450/copernicus.json. The correction is applied by
pipeline.tile.sources.Shifted; blending GLO-30 into the lidar pyramid across levels is not
implemented yet (pipeline/README.md, Fuse).
"""
import json
import time

import numpy as np
import rasterio
from scipy import ndimage

from .. import RAW, STW, catalog
from ..normalize import to_world
from ..tile.sources import CopernicusTiles
from . import apply_shift, estimate_shift, robust, slope_deg
from .lidar import landcover

FZ = STW / "derived/fuse/x43y450"
OPEN = (30, 40, 60)
STEP = 10
BOX = 31


def grids():
    res = json.loads((FZ / "fuse.json").read_text())
    with rasterio.open(FZ / "fused_h.tif") as s:
        z = s.read(1)
        tr = s.transform
    with rasterio.open(FZ / "change.tif") as s:
        ch = s.read(1) > 0
    v = np.isfinite(z)
    num = ndimage.uniform_filter(np.where(v, z, 0.0).astype(np.float64), BOX, mode="constant")
    den = ndimage.uniform_filter(v.astype(np.float64), BOX, mode="constant")
    zb = np.where(den > 0.99, num / np.maximum(den, 1e-9), np.nan)
    r = np.arange(STEP // 2, z.shape[0], STEP)
    c = np.arange(STEP // 2, z.shape[1], STEP)
    R, C = np.meshgrid(r, c, indexing="ij")
    E = tr.c + (C + 0.5) * tr.a
    N = tr.f + (R + 0.5) * tr.e
    H = zb[R, C]
    chg = ndimage.maximum_filter(ch, BOX)[R, C]
    wc = landcover(tr, z.shape)[R, C]
    del z, num, den, zb
    lat, lon, h = to_world(res["output_datum"], E.ravel(), N.ravel(), np.nan_to_num(H.ravel()))
    h = np.where(np.isfinite(H.ravel()), h, np.nan).reshape(H.shape)
    it = catalog.load("copernicus-glo30-utah")
    cop = CopernicusTiles({(40, -112): RAW / "copernicus_glo30/Copernicus_DSM_COG_10_N40_00_W112_00_DEM.tif"},
                          it.datum, res_code="10")
    hc = cop.heights(lat.reshape(H.shape), lon.reshape(H.shape))
    return h.astype(np.float32), hc.astype(np.float32), wc, chg


def fit(ref, cop, use):
    z = np.where(use, cop, np.nan).astype(np.float32)
    ue, un, dz, sig, n = estimate_shift(ref, z, STEP, slope_range=(5.0, 35.0), max_dev=5.0)
    zs = apply_shift(cop, ue, un, STEP)
    flat = use & (slope_deg(ref, STEP) < 5.0)
    b = robust((ref - zs)[flat])
    return {"shift_e_m": round(ue, 3), "shift_n_m": round(un, 3), "bias_m": round(b[0], 4),
            "bias_nmad_m": round(b[1], 4), "n_flat": b[2], "shift_fit_nmad_m": round(sig, 3), "n_slope": n}


def score(ref, cop, use, f):
    zs = apply_shift(cop, f["shift_e_m"], f["shift_n_m"], STEP) + f["bias_m"]
    flat = use & (slope_deg(ref, STEP) < 5.0)
    slope = use & (slope_deg(ref, STEP) >= 5.0)
    return {"flat_open": robust((ref - zs)[flat]), "sloped_open": robust((ref - zs)[slope])}


def run():
    t0 = time.time()
    ref, cop, wc, chg = grids()
    use = np.isin(wc, OPEN) & ~chg & np.isfinite(ref) & np.isfinite(cop)
    full = fit(ref, cop, use)
    raw = {"flat_open": robust((ref - cop)[use & (slope_deg(ref, STEP) < 5.0)]),
           "sloped_open": robust((ref - cop)[use & (slope_deg(ref, STEP) >= 5.0)])}
    half = np.zeros(ref.shape, bool)
    half[: ref.shape[0] // 2] = True
    cv = {}
    for name, train in (("fit_north_test_south", half), ("fit_south_test_north", ~half)):
        f = fit(ref, cop, use & train)
        cv[name] = {"fit": f, "test": score(ref, cop, use & ~train, f)}
    res = {"task": "data-pipeline-0006", "what": "lidar minus Copernicus GLO-30 (world frame), open ground",
           "grid_m": STEP, "lidar_box_m": BOX, "open_worldcover_classes": OPEN,
           "n_open": int(use.sum()),
           "correction": dict(full, rule="cop_corrected(x) = cop(x + shift) + bias"),
           "before": raw, "after_in_sample": score(ref, cop, use, full), "cross_validation": cv,
           "seconds": round(time.time() - t0, 1)}
    (FZ / "copernicus.json").write_text(json.dumps(res, indent=1))
    print(json.dumps({k: res[k] for k in ("correction", "before", "after_in_sample")}, indent=1))
    return res


if __name__ == "__main__":
    np.seterr(invalid="ignore")
    run()
