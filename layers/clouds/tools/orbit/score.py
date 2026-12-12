"""Orbit-cloud scorecard (clouds-0021): live-engine nadir stills vs a satellite reference.

Every image goes onto one ground grid: an orthographic tangent plane at the spot (x east,
y north, km), cell size r per view. The engine stills come from make_path.py's nadir stack
(pose known, image up = north), the reference is an EPSG:4326 GIBS image whose box is in
$STW_DATA/refs/clouds/orbit/boxes.txt. Engine pixels and reference pixels are box-averaged
into the cells they land in (rays meet a sphere at H_REF above sea level), so both are
compared at the same footprint, never finer than the reference's own pixel.

Per view (engine vs reference, same grid):
  cf        cloud fraction (mask: normalised luminance > 0.6 and saturation < 0.3)
  cf_blk_r  correlation of 8 x 8-cell block cloud fractions (where the clouds are)
  d50_km    median equivalent diameter of cloud cells; n_per_1e4 cells per 10^4 km^2
  size_slope slope of the cumulative cell-size distribution N(>d) between 3 cells and 1/4 extent
  veil      fraction of cells with normalised luminance 0.35 to 0.6 (brighter than ground,
            darker than cloud: the "smeared veil")
  contrast  median normalised luminance of cloud cells / that of clear cells
  edge_km   edge width: (median cloud - median clear) / mean |grad| on mask edges, in km
  psd_slope slope of the radially averaged power spectrum of luminance, 4 cells to extent / 4
Across the engine's views (the field must be the same at every altitude):
  xs_dmean  mean |block luminance difference| between a view and the next finer one, the
            finer one averaged onto the coarser grid (clouds.lod_reflectance_delta's idea)
  xs_iou    IoU of the coarser mask and the finer view's mask averaged onto it (> 0.5)
"Luminance" is the linear red channel (see lum), normalised per image by its own 99.5th percentile, so the satellite's
stretch and the engine's exposure cancel; thresholds are the same for both.

  python3 score.py RUN_DIR SPOT LAT LON REF.png [--views 3000:40,1000:50,...] [--out JSON]
RUN_DIR holds on/shot-00050.ppm, shot-00250.ppm, ... (view k: frame 200 k + 50) and off/... (clouds on and off, same fixed exposure).
"""
import argparse
import json
import math
import os
import sys

import numpy as np
from PIL import Image
from scipy import ndimage

R_EARTH = 6371.0
H_REF = 4.0          # km above sea level where rays are cut (typical cloud height here)
DEFAULT_VIEWS = "3000:40,1000:50,300:50,60:60,10:70"
GRID_N = 256          # cells across the analysed square (central part of the view)


def srgb_to_lin(a):
    a = a.astype(np.float64) / 255.0
    return np.where(a <= 0.04045, a / 12.92, ((a + 0.055) / 1.055) ** 2.4)


def load_rgb(path):
    return srgb_to_lin(np.asarray(Image.open(path).convert("RGB")))


def tangent_xy(lat, lon, lat0, lon0, r=R_EARTH + H_REF):
    la, lo, la0 = np.radians(lat), np.radians(lon - lon0), math.radians(lat0)
    x = r * np.cos(la) * np.sin(lo)
    y = r * (np.sin(la) * math.cos(la0) - np.cos(la) * math.sin(la0) * np.cos(lo))
    return x, y


def engine_xy(w, h, alt_km, fov_deg):
    """Tangent-plane (x, y) km of every pixel of a nadir still; NaN where the ray misses."""
    t = math.tan(math.radians(fov_deg) / 2)
    xs = (2 * (np.arange(w) + 0.5) / w - 1) * t * w / h
    ys = (1 - 2 * (np.arange(h) + 0.5) / h) * t
    dx, dy = np.meshgrid(xs, ys)
    d = np.stack([dx, dy, -np.ones_like(dx)], -1)
    d /= np.linalg.norm(d, axis=-1, keepdims=True)
    # camera at (0, 0, R + alt) above the sphere centre at the origin; sphere radius R + H_REF
    c = np.array([0.0, 0.0, R_EARTH + alt_km])
    rs = R_EARTH + H_REF
    b = d @ c
    disc = b * b - (c @ c - rs * rs)
    tt = -b - np.sqrt(np.where(disc > 0, disc, np.nan))
    q = c + d * tt[..., None]
    return q[..., 0], q[..., 1]


def bin_mean(x, y, vals, half, n):
    """Box-average vals (N x C) into an n x n grid over [-half, half]^2 (row 0 = north)."""
    ok = np.isfinite(x) & np.isfinite(y) & (np.abs(x) < half) & (np.abs(y) < half) & np.all(np.isfinite(vals), -1)
    i = ((half - y[ok]) / (2 * half) * n).astype(int).clip(0, n - 1)
    j = ((x[ok] + half) / (2 * half) * n).astype(int).clip(0, n - 1)
    k = i * n + j
    cnt = np.bincount(k, minlength=n * n)
    out = np.stack([np.bincount(k, weights=v[ok], minlength=n * n) for v in vals.T], -1)
    with np.errstate(invalid="ignore", divide="ignore"):
        out = out / cnt[:, None]
    return out.reshape(n, n, -1), cnt.reshape(n, n)


def ref_box(spot_file, name):
    for line in open(spot_file):
        if line.startswith(name + " "):
            p = line.split()
            s, n = (float(v) for v in p[p.index("lat") + 1].split(".."))
            w, e = (float(v) for v in p[p.index("lon") + 1].split(".."))
            return s, n, w, e
    raise SystemExit(f"no box for {name} in {spot_file}")


def lum(rgb):
    # Red channel (0.64 um: MODIS band 1, ABI band 2): the satellite products are Rayleigh
    # corrected and the engine's view from orbit is not; Rayleigh path radiance is about 4x
    # smaller in red than in green and 8x smaller than in blue, so red compares them fairest.
    return rgb[..., 0]


def features(rgb, r_km):
    """Scorecard numbers of one gridded image (NaN cells ignored)."""
    good = np.all(np.isfinite(rgb), -1)
    y = np.where(good, lum(np.nan_to_num(rgb)), np.nan)
    p = np.nanpercentile(y, 99.5)
    yn = y / max(p, 1e-6)
    mx = np.nanmax(rgb, -1)
    mn = np.nanmin(rgb, -1)
    sat = (mx - mn) / np.maximum(mx, 1e-6)
    mask = good & (yn > 0.6) & (sat < 0.3)
    n = yn.shape[0]
    f = {"cf": float(mask[good].mean())}
    blk = n // 8
    f["_blocks"] = mask[: blk * 8, : blk * 8].reshape(8, blk, 8, blk).mean((1, 3))
    lab, nl = ndimage.label(mask)
    if nl:
        area = np.bincount(lab.ravel())[1:] * r_km * r_km
        d = 2 * np.sqrt(area / math.pi)
        f["d50_km"] = float(np.median(d))
        f["n_per_1e4"] = float(nl / (good.sum() * r_km * r_km) * 1e4)
        lo, hi = 3 * r_km, n * r_km / 4
        ds = np.sort(d)[::-1]
        cum = np.arange(1, len(ds) + 1)
        sel = (ds >= lo) & (ds <= hi)
        f["size_slope"] = float(np.polyfit(np.log(ds[sel]), np.log(cum[sel]), 1)[0]) if sel.sum() >= 5 else None
    else:
        f.update(d50_km=None, n_per_1e4=0.0, size_slope=None)
    v = yn[good]
    f["veil"] = float(((v > 0.35) & (v <= 0.6)).mean())
    cl, clr = yn[mask], yn[good & ~mask]
    f["contrast"] = float(np.median(cl) / max(np.median(clr), 1e-6)) if cl.size > 20 and clr.size > 20 else None
    gy, gx = np.gradient(np.nan_to_num(yn, nan=np.nanmean(yn)))
    g = np.hypot(gx, gy)
    edge = mask & ~ndimage.binary_erosion(mask) & good
    if edge.sum() > 20 and f["contrast"]:
        f["edge_km"] = float((np.median(cl) - np.median(clr)) / max(g[edge].mean(), 1e-9) * r_km)
    else:
        f["edge_km"] = None
    z = np.nan_to_num(yn - np.nanmean(yn))
    win = np.outer(np.hanning(n), np.hanning(n))
    ps = np.abs(np.fft.fftshift(np.fft.fft2(z * win))) ** 2
    ky, kx = np.indices(ps.shape) - n // 2
    kr = np.hypot(kx, ky).astype(int)
    prof = np.bincount(kr.ravel(), ps.ravel()) / np.maximum(np.bincount(kr.ravel()), 1)
    ks = np.arange(len(prof))
    sel = (ks >= 4) & (ks <= n // 4)
    f["psd_slope"] = float(np.polyfit(np.log(ks[sel]), np.log(prof[sel] + 1e-30), 1)[0]) if sel.sum() >= 3 else None
    f["_mask"] = mask
    f["_yn"] = yn
    f["_y"] = y
    f["_p"] = p
    return f


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("run")
    ap.add_argument("spot")
    ap.add_argument("lat", type=float)
    ap.add_argument("lon", type=float)
    ap.add_argument("ref")
    ap.add_argument("--views", default=DEFAULT_VIEWS)
    ap.add_argument("--ref-km", type=float, help="grid floor (km); default 1.5 x the reference pixel, so no cell is empty")
    ap.add_argument("--out")
    ap.add_argument("--sheet", help="write a contact sheet (engine on | reference | masks) here")
    a = ap.parse_args()
    views = [tuple(float(x) for x in v.split(":")) for v in a.views.split(",")]
    data = os.environ.get("STW_DATA", "/data/stw")
    s, nb, w, e = ref_box(os.path.join(data, "refs/clouds/orbit/boxes.txt"), a.spot + " " + os.path.basename(a.ref).split("_")[1])
    ref = load_rgb(a.ref)
    rh, rw = ref.shape[:2]
    lat = nb - (np.arange(rh) + 0.5) / rh * (nb - s)
    lon = w + (np.arange(rw) + 0.5) / rw * (e - w)
    lo2, la2 = np.meshgrid(lon, lat)
    if a.ref_km is None:
        a.ref_km = 1.5 * max((nb - s) / rh * 111.2, (e - w) / rw * 111.2 * math.cos(math.radians(a.lat)))
    rx, ry = tangent_xy(la2, lo2, a.lat, a.lon)
    res = {"spot": a.spot, "lat": a.lat, "lon": a.lon, "ref": os.path.basename(a.ref), "views": []}
    grids = []
    tiles = []
    for k, (alt, fov) in enumerate(views):
        shot = f"shot-{200 * k + 50:05d}.ppm"
        on = load_rgb(os.path.join(a.run, "on", shot))
        hh, ww = on.shape[:2]
        ex, ey = engine_xy(ww, hh, alt, fov)
        # analysed square: the view's central square (vertical half extent), cut where rays miss
        half = float(np.nanmax(np.abs(ey[:, ww // 2])) * 0.95)
        r_km = max(2 * half / GRID_N, a.ref_km)
        n = int(round(2 * half / r_km))
        has_ref = n >= 32
        if not has_ref:
            # the reference does not resolve this view: engine-only statistics at full grid
            n = GRID_N
            r_km = 2 * half / n
        eg, _ = bin_mean(ex.ravel(), ey.ravel(), on.reshape(-1, 3), half, n)
        rg, _ = bin_mean(rx.ravel(), ry.ravel(), ref.reshape(-1, 3), half, n)
        fe = features(eg, r_km)
        fr = features(rg, r_km) if has_ref else {k: None for k in fe}
        v = {"alt_km": alt, "fov": fov, "cell_km": round(r_km, 3), "n": n}
        for key in fe:
            if key.startswith("_"):
                continue
            v[key] = {"engine": fe[key], "ref": fr[key]}
        v["cf_blk_r"] = float(np.corrcoef(fe["_blocks"].ravel(), fr["_blocks"].ravel())[0, 1]) \
            if has_ref and fe["_blocks"].std() > 0 and fr["_blocks"].std() > 0 else None
        res["views"].append(v)
        grids.append((half, r_km, n, fe["_y"], fe["_p"]))
        tiles.append((eg, rg, fe["_mask"], fr["_mask"] if has_ref else np.zeros_like(fe["_mask"])))
    # cross-scale: each view vs the next finer one, the finer one's linear luminance (fixed
    # exposure, so comparable) box-averaged onto the coarser grid. Both masks are thresholded
    # after averaging (0.6 of the coarser view's p99.5), so a consistent field scores 0 and 1.
    xs = []
    for k in range(len(grids) - 1):
        h0, r0, n0, y0, p0 = grids[k]
        h1, r1, n1, y1, _ = grids[k + 1]
        c1 = (np.arange(n1) + 0.5) / n1 * 2 * h1 - h1
        X, Y = np.meshgrid(c1, -c1)
        yb, cnt = bin_mean(X.ravel(), Y.ravel(), y1.reshape(-1, 1), h0, n0)
        full = (cnt >= 0.8 * (r0 / r1) ** 2) & np.isfinite(y0)
        if full.sum() < 4:
            xs.append(None)
            continue
        a0, a1 = y0[full] / p0, yb[..., 0][full] / p0
        d = np.abs(a0 - a1)
        m0, m1 = a0 > 0.6, a1 > 0.6
        xs.append({"pair_km": [views[k][0], views[k + 1][0]], "cells": int(full.sum()),
                   "xs_dmean": float(np.mean(d)), "xs_d95": float(np.percentile(d, 95)),
                   "xs_bias": float(np.mean(a1 - a0)),
                   "xs_iou": float((m0 & m1).sum() / max((m0 | m1).sum(), 1)) if (m0 | m1).any() else None})
    res["cross_scale"] = xs
    js = json.dumps(res, indent=1)
    if a.out:
        open(a.out, "w").write(js)
    print(js)
    if a.sheet:
        def to8(g):
            g = np.nan_to_num(g / max(np.nanpercentile(lum(g), 99.5), 1e-6))
            return Image.fromarray((np.clip(g, 0, 1) ** (1 / 2.2) * 255).astype(np.uint8))
        t = 200
        sheet = Image.new("RGB", (t * 4, t * len(tiles)))
        for k, (eg, rg, me, mr) in enumerate(tiles):
            for c, im in enumerate([to8(eg), to8(rg), Image.fromarray((me * 255).astype(np.uint8)).convert("RGB"),
                                    Image.fromarray((mr * 255).astype(np.uint8)).convert("RGB")]):
                sheet.paste(im.resize((t, t), Image.BILINEAR), (c * t, k * t))
        sheet.save(a.sheet, quality=88)


if __name__ == "__main__":
    main()
