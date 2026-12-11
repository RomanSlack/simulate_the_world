"""Fuse the 3DEP 1 m collections of tile x43y450 into one surface (task data-pipeline-0006).

    python -I pipeline/run.py fuse.lidar [--quick]

Collections (catalog items, oldest first): UT_Wasatch_L4_2013 (GEOID12A), UT_StatewideNCentral
_2020 (GEOID12B), UT_2023SaltLakeCo (GEOID18). All three share one NAD83(2011) / UTM 12N 1 m
grid, so the fuse runs on that grid in NAD83(2011) ellipsoidal heights: the NAD83(2011) to
ITRF2020 Helmert is the same function for all three, so differences (biases, steps) are the
same in the world frame to well under a millimetre. The output raster carries a datum record
(NAD83(2011), ellipsoidal) and goes through pipeline.normalize like any other source.

Anchor: the newest collection (2023). Its absolute level is not better known than the 2020
one (only one NGS mark in the tile has a GPS ellipsoidal height, LO0873, and it is a monument
top): the anchor choice only fixes which datum realization the valley sits in.

Outputs in $STW_DATA/derived/fuse/x43y450[-quick]/:
    fused_h.tif   float32, NAD83(2011) ellipsoidal metres, NaN no data
    source.tif    u8 index of the dominant collection (0 = 2013, 1 = 2020, 2 = 2023; 255 none)
    change.tif    u8 epoch-change mask, bit k set where collection k moved > 1.5 m relative to
                  the newer reference (handed to the un-human stage)
    fuse.json     bias table, shifts, cross-validated seam metrics, mask version
"""
import hashlib
import json
import sys
import time

import numpy as np
import rasterio
from pyproj import Transformer
from rasterio.warp import Resampling, reproject

from .. import STW, catalog
from ..normalize import check_record, geoid_n
from . import (WC_BUILT, apply_shift, bias_field, change_mask, composite, estimate_shift, robust,
               slope_deg, stable_mask)

ITEMS = ["usgs-3dep-1m-ut-wasatch-l4-2013", "usgs-3dep-1m-ut-statewide-ncentral-2020",
         "usgs-3dep-1m-ut-2023-saltlakeco"]
SHORT = ["2013", "2020", "2023"]
WORLDCOVER = STW / "raw/esa_worldcover/worldcover2021_aoi_x43y450.tif"
OUT = STW / "derived/fuse"
# quick window: 2 km x 2 km across the 2020/2023 boundary at Little Cottonwood mouth, with
# 2013 underneath (rows, cols of the 10,012 x 10,012 grid)
QUICK = (slice(7000, 9000), slice(3000, 5000))

PARAMS = {"feather_px": 16, "bin_m": 100, "sigma_bins": 1.5, "prior_weight": 0.05,
          "stable_max_slope_deg": 10.0, "stable_band": [4.0, 0.25], "change_threshold_m": 1.5,
          "change_min_px": 50, "change_dilate_px": 3, "cv_block_m": 200, "segment_m": 250,
          "segment_min_n": 30}

FUSED_DATUM = {
    "horizontal_frame": "NAD83(2011)", "horizontal_crs": "EPSG:6341", "coordinate_epoch": "plate-fixed",
    "vertical_datum": "ellipsoidal", "geoid_model": "none", "pixel_registration": "area", "units": "m",
    "sources": {k: "pipeline/fuse/lidar.py: fused from the 3DEP items' own datum records"
                for k in ("horizontal_frame", "horizontal_crs", "vertical_datum", "geoid_model",
                          "pixel_registration")},
}


def load(item, win):
    d = check_record(item.datum)
    if d["horizontal_frame"] != "NAD83(2011)" or d["horizontal_crs"] != "EPSG:6341":
        raise ValueError(f"{item.id}: fuse.lidar needs NAD83(2011) / EPSG:6341 collections")
    path = catalog.local(item.doc["assets"]["dem"]["stw:local_path"])
    with rasterio.open(path) as s:
        a = s.read(1, window=rasterio.windows.Window.from_slices(*win, height=s.height, width=s.width))
        nod = s.nodata
        tr = s.window_transform(rasterio.windows.Window.from_slices(*win, height=s.height, width=s.width))
    a = a.astype(np.float32)
    if nod is not None:
        a[a == nod] = np.nan
    a[(a < -1000) | (a > 10000)] = np.nan
    return a, tr


def add_geoid(a, tr, model, step=100):
    """H + N: geoid evaluated on knots every `step` samples, bilinear between them (the
    geoid grids are 1 arc-minute, so this adds well under 1 mm)."""
    H, W = a.shape
    ri = np.unique(np.r_[np.arange(0, H, step), H - 1])
    ci = np.unique(np.r_[np.arange(0, W, step), W - 1])
    E = tr.c + (ci + 0.5) * tr.a
    Nn = tr.f + (ri + 0.5) * tr.e
    EE, NN = np.meshgrid(E, Nn)
    t = Transformer.from_crs("EPSG:6341", "EPSG:6318", always_xy=True, only_best=True)
    lon, lat = t.transform(EE, NN)
    knots = geoid_n(model, lat, lon)
    from scipy.interpolate import RegularGridInterpolator
    f = RegularGridInterpolator((ri, ci), knots)
    cols = np.arange(W)
    for r0 in range(0, H, 1000):
        rr = np.arange(r0, min(H, r0 + 1000))
        RR, CC = np.meshgrid(rr, cols, indexing="ij")
        a[r0:r0 + rr.size] += f(np.stack([RR.ravel(), CC.ravel()], 1)).reshape(RR.shape).astype(np.float32)
    return a, (float(knots.min()), float(knots.max()))


def landcover(tr, shape):
    wc = np.zeros(shape, np.uint8)
    with rasterio.open(WORLDCOVER) as s:
        reproject(rasterio.band(s, 1), wc, dst_transform=tr, dst_crs="EPSG:26912", resampling=Resampling.nearest)
    return wc


def cv_folds(shape, block):
    r = np.arange(shape[0])[:, None] // block
    c = np.arange(shape[1])[None, :] // block
    return ((r + c) % 2).astype(np.uint8)


def segment_steps(d, mask, seg, min_n):
    """Median of d per seg x seg square over mask, for squares with >= min_n samples.
    Returns an (m, 3) array: centre row, centre col (samples), median."""
    r, c = np.nonzero(mask)
    if r.size == 0:
        return np.zeros((0, 3))
    key = (r // seg) * 100000 + (c // seg)
    v = d[r, c]
    o = np.argsort(key, kind="stable")
    key, v = key[o], v[o]
    u, s0, n = np.unique(key, return_index=True, return_counts=True)
    rows = [((uk // 100000 + 0.5) * seg, (uk % 100000 + 0.5) * seg, np.median(v[a:a + k]))
            for uk, a, k in zip(u, s0, n) if k >= min_n]
    return np.array(rows).reshape(-1, 3)


def step_stats(d, pave, flat, seg, min_n, keep=None, tag=""):
    out = {}
    fin = np.isfinite(d)
    for name, m in (("pavement", pave & fin), ("flat_ground", flat & fin)):
        med, nm, n = robust(d[m])
        segs = segment_steps(d, m, seg, min_n)
        if keep is not None:
            keep[f"{tag}{name}"] = segs
        a = np.abs(segs[:, 2])
        out[name] = {"median_m": round(med, 4), "nmad_m": round(nm, 4), "n": n,
                     "segments": int(a.size),
                     "segment_abs_median_m": round(float(np.median(a)), 4) if a.size else None,
                     "segment_abs_p90_m": round(float(np.percentile(a, 90)), 4) if a.size else None}
    return out


def run(quick=False, overrides=None):
    """overrides: {param: value}; when given, only the metrics are computed and one line is
    appended to $STW_DATA/derived/fuse/sweep.jsonl (no rasters written)."""
    t0 = time.time()
    P = dict(PARAMS, **(overrides or {}))
    win = QUICK if quick else (slice(None), slice(None))
    items = [catalog.load(i) for i in ITEMS]
    dates = [it.p["stw:collected"][1] for it in items]
    assert dates == sorted(dates), "ITEMS must be oldest first"
    raw, tr = [], None
    geoids = {}
    for it in items:
        a, t = load(it, win)
        if tr is not None and not np.allclose(tuple(t)[:6], tuple(tr)[:6], atol=1e-3):
            raise ValueError(f"{it.id}: grid differs from the first collection's")
        tr = t
        a, rng = add_geoid(a, t, it.datum["geoid_model"])
        geoids[it.id] = [round(x, 4) for x in rng]
        raw.append(a)
        print(f"loaded {it.id} valid {np.isfinite(a).mean():.3f} ({time.time() - t0:.0f} s)", flush=True)
    shape = raw[0].shape
    px = float(tr.a)
    wc = landcover(tr, shape)
    n = len(raw)
    anchor = n - 1
    fold = cv_folds(shape, int(P["cv_block_m"] / px))
    corrected = [None] * n
    corrected[anchor] = raw[anchor]
    shifted = [None] * n
    shifted[anchor] = raw[anchor]
    change = np.zeros(shape, np.uint8)
    table = {SHORT[anchor]: {"item": ITEMS[anchor], "role": "anchor", "shift_e_m": 0.0, "shift_n_m": 0.0,
                             "bias_m": 0.0}}
    cv_fields = {anchor: [np.zeros(1, np.float32)] * 2}
    ref = raw[anchor].copy()            # newest-wins surface of the collections done so far
    for k in range(n - 2, -1, -1):
        z = raw[k]
        ue, un, dz0, sig, ns = estimate_shift(ref, z, px)
        zs = apply_shift(z, ue, un, px)
        d = ref - zs
        pre = stable_mask(ref, zs, wc, None, P["stable_max_slope_deg"], P["stable_band"], px)
        g = robust(d[pre])[0]
        ch = change_mask(d - g, P["change_threshold_m"], P["change_min_px"], P["change_dilate_px"])
        change[ch] |= np.uint8(1 << k)
        st = stable_mask(ref, zs, wc, ch, P["stable_max_slope_deg"], P["stable_band"], px)
        field, info = bias_field(d, st, bin_px=int(P["bin_m"] / px), sigma_bins=P["sigma_bins"],
                                 prior_weight=P["prior_weight"])
        # cross-validation: the same fit from one checkerboard fold, scored on the other
        cv_fields[k] = []
        for f in (0, 1):
            ff, _ = bias_field(d, st & (fold != f), bin_px=int(P["bin_m"] / px), sigma_bins=P["sigma_bins"],
                               prior_weight=P["prior_weight"])
            cv_fields[k].append(ff)
        shifted[k] = zs
        corrected[k] = (zs + field).astype(np.float32)
        ref = np.where(np.isfinite(ref), ref, corrected[k])
        ch_area = float(ch.sum() * px * px / 1e4)
        dch = np.where(ch, d - g, np.nan)
        table[SHORT[k]] = {
            "item": ITEMS[k], "role": f"corrected to the newer collections (reference: {', '.join(SHORT[k + 1:])})",
            "shift_e_m": round(ue, 3), "shift_n_m": round(un, 3),
            "shift_fit": {"dz_m": round(dz0, 4), "resid_nmad_m": round(sig, 4), "n": ns},
            "bias_m": round(info["global_median_m"], 4), "bias_nmad_m": round(info["global_nmad_m"], 4),
            "n_stable": info["n_stable"], "field_range_m": [round(info["field_min_m"], 4), round(info["field_max_m"], 4)],
            "bins_used": info["bins_used"],
            "epoch_change_ha": round(ch_area, 2),
            "epoch_change_max_abs_m": round(float(np.nanmax(np.abs(dch))), 2) if ch.any() else 0.0,
        }
        print(f"{SHORT[k]}: shift E {ue:+.3f} N {un:+.3f} m, bias {info['global_median_m']:+.4f} m "
              f"(field {info['field_min_m']:+.3f} to {info['field_max_m']:+.3f}), change {ch_area:.1f} ha "
              f"({time.time() - t0:.0f} s)", flush=True)
        del d, pre, st, field
    # pairwise steps before and after (after = cross-validated fields), on the S4 populations
    pairs = {}
    segs_out = {}
    seg = int(P["segment_m"] / px)
    for a in range(n - 1, 0, -1):
        for b in range(a - 1, -1, -1):
            both = np.isfinite(raw[a]) & np.isfinite(raw[b])
            if both.sum() < 1000:
                continue
            notch = (change & np.uint8((1 << a) | (1 << b))) == 0     # the anchor's bit is never set
            sl = slope_deg(raw[a], px) < P["stable_max_slope_deg"]
            flat = both & sl & notch & (wc != 80)
            pave = flat & (wc == WC_BUILT)
            tag = f"{SHORT[a]}-{SHORT[b]}/"
            before = step_stats(raw[a] - raw[b], pave, flat, seg, P["segment_min_n"], segs_out, tag + "before/")
            after_d = np.full(shape, np.nan, np.float32)
            for f in (0, 1):
                m = both & (fold == f)
                ca = shifted[a][m] + (cv_fields[a][f][m] if a != anchor else 0.0)
                cb = shifted[b][m] + cv_fields[b][f][m]
                after_d[m] = ca - cb
            after = step_stats(after_d, pave, flat, seg, P["segment_min_n"], segs_out, tag + "after_cv/")
            fitted = step_stats(corrected[a] - corrected[b], pave, flat, seg, P["segment_min_n"])
            pairs[f"{SHORT[a]}-{SHORT[b]}"] = {"overlap_km2": round(float(both.sum() * px * px / 1e6), 3),
                                               "before": before, "after_cv": after, "after_in_sample": fitted}
            print(f"{SHORT[a]}-{SHORT[b]}: pavement median {before['pavement']['median_m']:+.4f} -> "
                  f"{after['pavement']['median_m']:+.4f} m (cv), segments |step| median "
                  f"{before['flat_ground']['segment_abs_median_m']} -> {after['flat_ground']['segment_abs_median_m']}",
                  flush=True)
    del after_d, cv_fields
    if overrides:
        OUT.mkdir(parents=True, exist_ok=True)
        line = {"quick": quick, "overrides": overrides,
                "pairs": {p: {w: v[w]["pavement"] | {"flat_segment_abs_median_m": v[w]["flat_ground"]["segment_abs_median_m"],
                                                     "flat_segment_abs_p90_m": v[w]["flat_ground"]["segment_abs_p90_m"]}
                              for w in ("before", "after_cv")} for p, v in pairs.items()}}
        with open(OUT / "sweep.jsonl", "a") as f:
            f.write(json.dumps(line) + "\n")
        return line
    fused, source = composite(corrected, P["feather_px"])
    out = OUT / ("x43y450-quick" if quick else "x43y450")
    out.mkdir(parents=True, exist_ok=True)
    prof = dict(driver="GTiff", width=shape[1], height=shape[0], count=1, crs="EPSG:26912", transform=tr,
                compress="zstd", tiled=True, blockxsize=512, blockysize=512)
    write(out / "fused_h.tif", fused, dict(prof, dtype="float32", nodata=np.nan, predictor=3))
    write(out / "source.tif", source, dict(prof, dtype="uint8", nodata=255))
    write(out / "change.tif", change, dict(prof, dtype="uint8", nodata=None))
    for k in range(n - 1):     # correction fields at 10 m for the figures
        np.save(out / f"field_{SHORT[k]}.npy", (corrected[k] - shifted[k])[::10, ::10])
    np.savez(out / "segments.npz", **segs_out)
    mask_version = "x43y450-epoch-change-" + hashlib.sha256(change.tobytes()).hexdigest()[:12]
    seam = pairs.get(f"{SHORT[anchor]}-{SHORT[anchor - 1]}", {})
    res = {
        "task": "data-pipeline-0006", "tile": "x43y450", "quick": quick,
        "window_rows_cols": [[win[0].start, win[0].stop], [win[1].start, win[1].stop]],
        "params": P, "geoid_range_m": geoids,
        "output_datum": FUSED_DATUM,
        "bias_table": table,
        "epoch_change_mask": {"version": mask_version, "file": "change.tif",
                              "bits": {SHORT[k]: 1 << k for k in range(n - 1)},
                              "rule": f"|newer - older - bias| > {P['change_threshold_m']} m, components >= "
                                      f"{P['change_min_px']} samples, dilated {P['change_dilate_px']} samples"},
        "pairs": pairs,
        "pipeline/seam_step_m": abs(seam["after_cv"]["pavement"]["median_m"]) if seam else None,
        "seam_step_before_m": abs(seam["before"]["pavement"]["median_m"]) if seam else None,
        "source_fraction": {SHORT[k]: round(float((source == k).mean()), 4) for k in range(n)},
        "seconds": round(time.time() - t0, 1),
    }
    (out / "fuse.json").write_text(json.dumps(res, indent=1))
    print(f"wrote {out}, seam step {res['seam_step_before_m']} -> {res['pipeline/seam_step_m']} m, "
          f"{res['seconds']} s", flush=True)
    return res


def write(path, a, prof):
    part = path.with_name(path.name + ".part")
    with rasterio.open(part, "w", **prof) as d:
        d.write(a, 1)
    part.rename(path)


if __name__ == "__main__":
    np.seterr(invalid="ignore")
    ov = {}
    for a in sys.argv[1:]:
        if "=" in a:
            k, v = a.split("=", 1)
            if k not in PARAMS:
                sys.exit(f"unknown parameter {k}")
            ov[k] = type(PARAMS[k])(v)
    run(quick="--quick" in sys.argv, overrides=ov or None)
