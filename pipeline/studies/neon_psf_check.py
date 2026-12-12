"""Does the June albedo's low open-to-thicket contrast survive when NEON is blurred to what
HLS can resolve, and where does the 18 to 19% brightness excess against NEON come from?
(Follow-up to neon_albedo_check.py, 2026-12-12.)

  extract:  per NEON REDB tile (the ones neon_albedo_check.py used): download reflectance and
            CHM to $NEON_TMP one tile at a time, reduce to a 5 m grid (R, G, B at the albedo
            render bands, valid share, canopy share CHM >= 2 m), write
            $STW_DATA/studies/neon_redb/neon5m/<e>_<n>.npz (about 1 MB each), delete the tile.
  analyse:  mosaic the 5 m grids (UTM 12N), blur with an HLS-like point spread (30 m pixel box
            convolved with a Gaussian of sigma 0, 15 or 25 m: OLI and MSI optics plus the
            registration scatter of a 20-date median), average to level-18 cells exactly as
            hls_fetch.py bins pixels, and compare with the raw HLS June composite
            (composite_topo.npz, train median 2019-2022, and the 2023 median), with v4-june,
            per band: regression (slope, intercept) and open-to-thicket contrast by lidar cover.

v4-june on natural ground is the HLS composite times the per-band MODIS gain
(build_albedo.hls_model: 0.952, 0.964, 0.867), so HLS against NEON is the sensor and season
part of any difference and the gain is the build part.
"""
import json
import os
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, os.environ.get("TERRAIN_TOOLS", str(Path(__file__).resolve().parents[2] / "layers/terrain/tools")))
from neon_redb_canopy import CHM, OUT, REFL, STW, TMP, fetch  # noqa: E402

BANDS = {"R": (620, 670), "G": (545, 565), "B": (459, 479)}
STEP = 5
G5 = OUT / "neon5m"
HLS = STW / "derived/terrain/albedo/hls-june/composite_topo.npz"
GAIN = np.array([0.9518, 0.9637, 0.8666])


def tiles():
    rows = [json.loads(s) for s in (OUT / "albedo_cells.jsonl").read_text().splitlines()]
    return [(r["e"], r["n"]) for r in rows if r["cells"]]


def block(x, s=STEP):
    r, c = x.shape[0] // s, x.shape[1] // s
    return x[:r * s, :c * s].reshape(r, s, c, s).sum(axis=(1, 3))


def extract():
    import h5py
    import rasterio
    TMP.mkdir(parents=True, exist_ok=True)
    G5.mkdir(parents=True, exist_ok=True)
    for e, n in tiles():
        dst = G5 / f"{e}_{n}.npz"
        if dst.exists():
            print("skip", e, n)
            continue
        h5 = fetch(REFL.format(e=e, n=n), TMP / f"{e}_{n}.h5")
        chmp = fetch(CHM.format(e=e, n=n), TMP / f"{e}_{n}_chm.tif")
        try:
            with h5py.File(h5, "r") as f:
                g = f["REDB"]["Reflectance"]
                data = g["Reflectance_Data"]
                scale = float(data.attrs.get("Scale_Factor", 10000.0))
                nodata = float(data.attrs.get("Data_Ignore_Value", -9999.0))
                wl = g["Metadata"]["Spectral_Data"]["Wavelength"][:]
                lo, hi = np.where(wl >= 455)[0][0], np.where(wl <= 685)[0][-1]
                sub = data[:, :, lo:hi + 1].astype(np.float32)
                wl = wl[lo:hi + 1]
            with rasterio.open(chmp) as src:
                chm = src.read(1).astype(np.float32)
        finally:
            h5.unlink(missing_ok=True)
            chmp.unlink(missing_ok=True)
        valid = (sub[..., 0] != nodata).astype(np.float64)
        out = {"valid": block(valid) / STEP ** 2}
        cnt = np.maximum(block(valid), 1)
        for b, (a, z) in BANDS.items():
            idx = np.where((wl >= a) & (wl <= z))[0]
            v = sub[..., idx].mean(-1) / scale
            out[b] = (block(np.where(valid > 0, v, 0.0)) / cnt).astype(np.float32)
        out["cover"] = (block(((chm >= 2) & (valid > 0)).astype(np.float64)) / cnt).astype(np.float32)
        np.savez_compressed(dst, e=e, n=n, **out)
        print(e, n, "ok", flush=True)


def analyse():
    from scipy.ndimage import gaussian_filter, uniform_filter
    from rasterio.warp import transform
    from albedo_fetch import latlon_to_face_cell
    from build_albedo import BORDER, PAGE, read_written
    tl = tiles()
    e0, n0 = min(e for e, _ in tl), min(n for _, n in tl)
    e1, n1 = max(e for e, _ in tl) + 1000, max(n for _, n in tl) + 1000
    W, H = (e1 - e0) // STEP, (n1 - n0) // STEP
    mos = {k: np.zeros((H, W)) for k in ("R", "G", "B", "valid", "cover")}
    for e, n in tl:
        z = np.load(G5 / f"{e}_{n}.npz")
        r0 = (n1 - (n + 1000)) // STEP  # rows run north to south
        c0 = (e - e0) // STEP
        for k in mos:
            mos[k][r0:r0 + 200, c0:c0 + 200] = z[k]
    w = mos["valid"]
    E, N = np.meshgrid(e0 + STEP * (np.arange(W) + 0.5), n1 - STEP * (np.arange(H) + 0.5))
    lon, lat = (np.array(v) for v in transform("EPSG:32612", "EPSG:4326", E.ravel().tolist(), N.ravel().tolist()))
    face, ci, cj = latlon_to_face_cell(lat, lon, 18)
    assert (face == 4).all()
    hz = np.load(HLS)
    hci0, hcj0, hni = int(hz["ci0"]), int(hz["cj0"]), int(hz["ni"])
    key = (cj - hcj0) * hni + (ci - hci0)
    keys, inv = np.unique(key, return_inverse=True)
    K = len(keys)
    wv = w.ravel()
    wc = np.bincount(inv, weights=wv, minlength=K)
    full = wc >= 0.95 * np.bincount(inv, minlength=K)  # cell fully on valid NEON
    # the cell must also be away from the mosaic edge and gaps by the blur reach (60 m)
    far = uniform_filter((w > 0.99).astype(float), size=2 * 60 // STEP + 1) > 0.999
    farc = np.bincount(inv, weights=far.ravel().astype(float), minlength=K) >= np.bincount(inv, minlength=K)
    cover = np.bincount(inv, weights=(mos["cover"] * w).ravel(), minlength=K) / np.maximum(wc, 1e-9)
    hb = hz["train_bgrn"].reshape(4, -1)[:, keys].astype(np.float64) / 1e4
    h23 = hz["y2023_bgrn"].reshape(4, -1)[:, keys].astype(np.float64) / 1e4
    hls = np.stack([hb[2], hb[1], hb[0]], -1)
    hls23 = np.stack([h23[2], h23[1], h23[0]], -1)
    pages = read_written(STW / "derived/terrain/albedo/v4-june", 18)
    v4 = np.full((K, 3), np.nan)
    for q, k in enumerate(keys):
        i, j = int(k % hni) + hci0, int(k // hni) + hcj0
        p = pages.get((4, i // PAGE, j // PAGE))
        if p is not None and p[j % PAGE + BORDER, i % PAGE + BORDER, 3] > 0.5:
            v = p[j % PAGE + BORDER, i % PAGE + BORDER]
            v4[q] = v[:3] / v[3]
    ok = full & farc & (hb[0] > 0) & (h23[0] > 0) & np.isfinite(v4[:, 0])
    print(f"cells: {K} touched, {ok.sum()} full, away from edges, with HLS train, 2023 and v4")
    openc, thick = ok & (cover < 0.2), ok & (cover > 0.5)
    print(f"open (cover < 0.2) {openc.sum()}, thicket (cover > 0.5) {thick.sum()}")

    def show(name, x):
        m = x[ok].mean(0)
        o, t = x[openc].mean(0), x[thick].mean(0)
        print(f"  {name:24s} mean {m.round(4)}  open {o.round(4)} r/g {o[0] / o[1]:.2f}  thicket {t.round(4)} r/g {t[0] / t[1]:.2f}  open-thicket {(o - t).round(4)}")
        return o - t

    print("references")
    d_hls = show("HLS train (raw)", hls)
    show("HLS 2023 (raw)", hls23)
    show("HLS train x gain", hls * GAIN)
    show("v4-june", v4)
    for sig in (None, 0, 15, 25):
        if sig is None:
            bl = {b: mos[b] for b in BANDS}
            name = "NEON, no blur"
        else:
            bl = {}
            for b in BANDS:
                num, den = mos[b] * w, w.copy()
                num, den = uniform_filter(num, 30 // STEP), uniform_filter(den, 30 // STEP)
                if sig:
                    num, den = gaussian_filter(num, sig / STEP), gaussian_filter(den, sig / STEP)
                bl[b] = num / np.maximum(den, 1e-9)
            name = f"NEON box30 + gauss {sig} m"
        nb = np.stack([np.bincount(inv, weights=(bl[b] * w).ravel(), minlength=K) / np.maximum(wc, 1e-9) for b in BANDS], -1)
        print(name)
        d_n = show("NEON", nb)
        print(f"    HLS contrast / NEON contrast {(d_hls / d_n).round(2)}  (v4 the same: the gain scales both)")
        for c, b in enumerate("RGB"):
            x, y = nb[ok, c], hls[ok, c]
            A = np.c_[x, np.ones_like(x)]
            (s, i0), *_ = np.linalg.lstsq(A, y, rcond=None)
            r = np.corrcoef(x, y)[0, 1]
            print(f"    {b}: HLS = {s:.2f} x NEON + {i0:+.4f}  r {r:.2f}  HLS/NEON mean {y.mean() / x.mean():.2f}")


def phenology():
    """Trend of HLS reflectance with day of year inside the June window (day 161 to 184) over
    the NEON cells: per granule, the mean anomaly of each cell against its own train median,
    then a line through (day, anomaly). Extrapolated to NEON's flight day it says how much of
    the brightness gap June-to-July change could explain."""
    import re
    hz = np.load(HLS)
    hci0, hcj0, hni = int(hz["ci0"]), int(hz["cj0"]), int(hz["ni"])
    cells = [c for r in map(json.loads, (OUT / "albedo_cells.jsonl").read_text().splitlines()) for c in r["cells"]]
    idx = np.unique([(c["j"] - hcj0) * hni + (c["i"] - hci0) for c in cells])
    cov = {(c["j"] - hcj0) * hni + (c["i"] - hci0): c["cover2m"] for c in cells}
    med = hz["train_bgrn"].reshape(4, -1)[:, idx].astype(np.float64) / 1e4
    rows = []
    for p in sorted((HLS.parent / "g").glob("*.npz")):
        m = re.search(r"\.(\d{4})(\d{3})T", p.name)
        if not m:
            continue
        year, doy = int(m.group(1)), int(m.group(2))
        z = np.load(p)
        sel = np.isin(z["idx"], idx)
        if sel.sum() < 300:
            continue
        gi = z["idx"][sel]
        v = z["v"][:, sel].T.astype(np.float64) / 1e4
        pos = np.searchsorted(idx, gi)
        base = med[:, pos].T
        good = base[:, 0] > 0
        an = (v[good, :3] - base[good, :3])  # b, g, r anomalies
        openm = np.array([cov[k] < 0.2 for k in gi[good]])
        rows.append((year, doy, int(good.sum()), an.mean(0), an[openm].mean(0) if openm.sum() > 30 else np.full(3, np.nan), "S30" if "S30" in p.name else "L30"))
    print(f"{len(rows)} granules over the NEON cells")
    d = np.array([r[1] for r in rows], float)
    for name, col in (("all cells", 3), ("open cells", 4)):
        a = np.array([r[col] for r in rows])
        okr = np.isfinite(a[:, 0])
        for c, b in ((2, "R"), (1, "G"), (0, "B")):
            s, i0 = np.polyfit(d[okr], a[okr, c], 1)
            print(f"  {name:10s} {b}: {s * 1e4:+.2f} e-4 per day (n {okr.sum()}), predicted day 173 {s * 173 + i0:+.4f}, day 200 {s * 200 + i0:+.4f}")
    for y in sorted({r[0] for r in rows}):
        a = np.array([r[3] for r in rows if r[0] == y])
        print(f"  {y}: {len(a)} granules, mean anomaly R {a[:, 2].mean():+.4f} G {a[:, 1].mean():+.4f} B {a[:, 0].mean():+.4f}")


def neon_cells(sig=15):
    """NEON blurred to HLS (30 m box plus a sigma-m Gaussian), averaged to level-18 cells, with
    the HLS train composite, NEON cover and the NEON tile of each cell."""
    from scipy.ndimage import gaussian_filter, uniform_filter
    from rasterio.warp import transform
    from albedo_fetch import latlon_to_face_cell
    tl = tiles()
    e0, n0 = min(e for e, _ in tl), min(n for _, n in tl)
    e1, n1 = max(e for e, _ in tl) + 1000, max(n for _, n in tl) + 1000
    W, H = (e1 - e0) // STEP, (n1 - n0) // STEP
    mos = {k: np.zeros((H, W)) for k in ("R", "G", "B", "valid", "cover")}
    tid = np.full((H, W), -1.0)
    for t, (e, n) in enumerate(tl):
        z = np.load(G5 / f"{e}_{n}.npz")
        r0, c0 = (n1 - (n + 1000)) // STEP, (e - e0) // STEP
        for k in mos:
            mos[k][r0:r0 + 200, c0:c0 + 200] = z[k]
        tid[r0:r0 + 200, c0:c0 + 200] = t
    w = mos["valid"]
    E, N = np.meshgrid(e0 + STEP * (np.arange(W) + 0.5), n1 - STEP * (np.arange(H) + 0.5))
    lon, lat = (np.array(v) for v in transform("EPSG:32612", "EPSG:4326", E.ravel().tolist(), N.ravel().tolist()))
    face, ci, cj = latlon_to_face_cell(lat, lon, 18)
    hz = np.load(HLS)
    hci0, hcj0, hni = int(hz["ci0"]), int(hz["cj0"]), int(hz["ni"])
    keys, inv = np.unique((cj - hcj0) * hni + (ci - hci0), return_inverse=True)
    K = len(keys)
    npx = np.bincount(inv, minlength=K)
    wc = np.bincount(inv, weights=w.ravel(), minlength=K)
    far = uniform_filter((w > 0.99).astype(float), size=2 * 60 // STEP + 1) > 0.999
    farc = np.bincount(inv, weights=far.ravel().astype(float), minlength=K) >= npx
    cover = np.bincount(inv, weights=(mos["cover"] * w).ravel(), minlength=K) / np.maximum(wc, 1e-9)
    tile = np.round(np.bincount(inv, weights=tid.ravel(), minlength=K) / npx).astype(int)
    nb = []
    for b in BANDS:
        num, den = uniform_filter(mos[b] * w, 30 // STEP), uniform_filter(w.copy(), 30 // STEP)
        if sig:
            num, den = gaussian_filter(num, sig / STEP), gaussian_filter(den, sig / STEP)
        nb.append(np.bincount(inv, weights=(num / np.maximum(den, 1e-9) * w).ravel(), minlength=K) / np.maximum(wc, 1e-9))
    hb = hz["train_bgrn"].reshape(4, -1)[:, keys].astype(np.float64) / 1e4
    ok = (wc >= 0.95 * npx) & farc & (hb[0] > 0)
    raw = np.stack([np.bincount(inv, weights=(mos[b] * w).ravel(), minlength=K) / np.maximum(wc, 1e-9) for b in BANDS], -1)
    cbar = {}
    for r in (150, 300, 600):
        num, den = gaussian_filter(mos["cover"] * w, r / STEP), gaussian_filter(w.copy(), r / STEP)
        cbar[r] = np.bincount(inv, weights=(num / np.maximum(den, 1e-9) * w).ravel(), minlength=K) / np.maximum(wc, 1e-9)
    return {"keys": keys, "ok": ok, "cover": cover, "tile": tile, "neon": np.stack(nb, -1), "hz": hz,
            "ntiles": len(tl), "neon_raw": raw, "cbar": cbar}


def hls_grid(hz):
    """Whole-AOI HLS train composite as (nj, ni, 3) rgb, nan where missing."""
    b = hz["train_bgrn"].astype(np.float64) / 1e4
    rgb = np.stack([b[2], b[1], b[0]], -1)
    rgb[b[0] <= 0] = np.nan
    return rgb


def env_mean(rgb, radius_cells):
    """Gaussian neighbourhood mean of each band, nan-aware."""
    from scipy.ndimage import gaussian_filter
    ok = np.isfinite(rgb[..., 0]).astype(float)
    out = np.empty_like(rgb)
    for c in range(3):
        num = gaussian_filter(np.nan_to_num(rgb[..., c]), radius_cells)
        out[..., c] = num / np.maximum(gaussian_filter(ok, radius_cells), 1e-6)
    return out


def invert():
    """Radiometric inversion of HLS toward NEON, fitted on half the NEON tiles, scored on the
    other half: (A) global affine NEON = (HLS - b) / a; (B) adjacency NEON = (HLS - beta env - c) / alpha
    with env the HLS neighbourhood mean (radius 0.5, 1, 2 km); then the effect on bright cells and
    on level-14 means over the whole AOI."""
    d = neon_cells(15)
    hz, keys, ok = d["hz"], d["keys"], d["ok"]
    ni = int(hz["ni"])
    rgb = hls_grid(hz)
    flat = rgb.reshape(-1, 3)
    hls = flat[keys]
    neon, cover, tile = d["neon"], d["cover"], d["tile"]
    ok = ok & np.isfinite(hls[:, 0])
    halves = [(tile % 2 == 0), (tile % 2 == 1)]
    print(f"cells {ok.sum()}: half A {(ok & halves[0]).sum()}, half B {(ok & halves[1]).sum()}")

    def score(name, est, sel):
        o, t = sel & (cover < 0.2), sel & (cover > 0.5)
        dn = neon[o].mean(0) - neon[t].mean(0)
        de = est[o].mean(0) - est[t].mean(0)
        rm = np.sqrt(((est[sel] - neon[sel]) ** 2).mean(0))
        print(f"    {name:34s} contrast/NEON {(de / dn).round(2)}  mean/NEON {(est[sel].mean(0) / neon[sel].mean(0)).round(2)}  rmse {rm.round(4)}  (n open {o.sum()}, thicket {t.sum()})")

    envs = {r: env_mean(rgb, r * 1000 / 33.0).reshape(-1, 3) for r in (0.5, 1.0, 2.0)}
    models = {}
    for fit_h, test_h, label in ((0, 1, "fit A, test B"), (1, 0, "fit B, test A")):
        fs, ts = ok & halves[fit_h], ok & halves[test_h]
        print(label)
        score("HLS raw", hls, ts)
        est = np.empty_like(hls)
        ab = []
        for c in range(3):
            a, b = np.polyfit(neon[fs, c], hls[fs, c], 1)
            est[:, c] = (hls[:, c] - b) / a
            ab.append((round(a, 3), round(b, 4)))
        score(f"A affine {ab}", est, ts)
        models[("A", fit_h)] = ab
        for r, env in envs.items():
            ev = env[keys]
            est = np.empty_like(hls)
            co = []
            for c in range(3):
                X = np.c_[neon[fs, c], ev[fs, c], np.ones(fs.sum())]
                al, be, cc = np.linalg.lstsq(X, hls[fs, c], rcond=None)[0]
                est[:, c] = (hls[:, c] - be * ev[:, c] - cc) / al
                co.append((round(al, 3), round(be, 3), round(cc, 4)))
            score(f"B adjacency r {r} km {co}", est, ts)
            models[("B", r, fit_h)] = co
    # whole AOI with the fit on all NEON cells: bright cells and level-14 means
    print("whole AOI, models fitted on all NEON cells")
    allc = ok
    for name in ("A", "B1"):
        est = np.empty_like(flat)
        for c in range(3):
            if name == "A":
                a, b = np.polyfit(neon[allc, c], hls[allc, c], 1)
                est[:, c] = (flat[:, c] - b) / a
            else:
                ev = envs[1.0]
                X = np.c_[neon[allc, c], ev[keys][allc, c], np.ones(allc.sum())]
                al, be, cc = np.linalg.lstsq(X, hls[allc, c], rcond=None)[0]
                est[:, c] = (flat[:, c] - be * ev[:, c] - cc) / al
        good = np.isfinite(flat[:, 0])
        lum = flat[good].mean(1)
        for lo, hi in ((0, 0.05), (0.05, 0.1), (0.1, 0.2), (0.2, 0.3), (0.3, 1)):
            m = (lum >= lo) & (lum < hi)
            if m.sum():
                print(f"  {name} HLS mean {lo}-{hi}: n {m.sum():8d}  HLS {flat[good][m].mean(0).round(4)} -> {est[good][m].mean(0).round(4)}  ratio {(est[good][m].mean(0) / flat[good][m].mean(0)).round(2)}  negative {(est[good][m] < 0).any(1).mean():.3f}")
        # level-14 blocks are 16 x 16 level-18 cells
        nj = flat.shape[0] // ni
        h = rgb.reshape(nj // 16, 16, ni // 16, 16, 3)
        e = est.reshape(nj, ni, 3).reshape(nj // 16, 16, ni // 16, 16, 3)
        hm, em = np.nanmean(h, axis=(1, 3)), np.nanmean(e, axis=(1, 3))
        okb = np.isfinite(hm[..., 0]) & np.isfinite(em[..., 0])
        rel = em[okb] / hm[okb]
        print(f"  {name} level-14 block mean ratio est/HLS: median {np.median(rel, 0).round(3)}, p5 {np.percentile(rel, 5, 0).round(3)}, p95 {np.percentile(rel, 95, 0).round(3)} (re-forced to MODIS by the build's ratio field)")


def unmix():
    """terrain-0033 candidate: add the contrast HLS misses, zero-mean in a neighbourhood,
    est = HLS + k (c - cbar_r), c = cell cover (CHM >= 2 m), cbar_r its Gaussian mean at radius r.
    k per band fitted on half the NEON tiles, scored on the other half against unblurred NEON
    cell means (the albedo a cell should have) and the sigma-15 blurred ones."""
    d = neon_cells(15)
    hz, keys, ok = d["hz"], d["keys"], d["ok"]
    hls = hls_grid(hz).reshape(-1, 3)[keys]
    ok = ok & np.isfinite(hls[:, 0])
    cover, tile, raw, blur = d["cover"], d["tile"], d["neon_raw"], d["neon"]
    halves = [(tile % 2 == 0), (tile % 2 == 1)]

    def contrast(x, sel):
        o, t = sel & (cover < 0.2), sel & (cover > 0.5)
        return x[o].mean(0) - x[t].mean(0)

    for r, cb in d["cbar"].items():
        dc = cover - cb
        kall = np.array([np.polyfit(dc[ok], (raw - hls)[ok, c], 1)[0] for c in range(3)])
        print(f"r {r} m, all NEON cells: k {kall.round(4)} (terrain-0033 K_UNMIX when r = 300)")
        for fit_h, test_h, label in ((0, 1, "fit A, test B"), (1, 0, "fit B, test A")):
            fs, ts = ok & halves[fit_h], ok & halves[test_h]
            k = np.array([np.polyfit(dc[fs], (raw - hls)[fs, c], 1)[0] for c in range(3)])
            est = hls + dc[:, None] * k
            print(f"r {r} m, {label}: k {k.round(4)}  contrast/raw NEON {(contrast(est, ts) / contrast(raw, ts)).round(2)} (HLS {(contrast(hls, ts) / contrast(raw, ts)).round(2)})"
                  f"  /blurred {(contrast(est, ts) / contrast(blur, ts)).round(2)}  rmse vs raw {np.sqrt(((est - raw)[ts] ** 2).mean(0)).round(4)} (HLS {np.sqrt(((hls - raw)[ts] ** 2).mean(0)).round(4)})")


if __name__ == "__main__":
    {"extract": extract, "analyse": analyse, "phenology": phenology, "invert": invert, "unmix": unmix}[sys.argv[1]]()
