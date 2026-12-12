"""terrain-0022: topographic illumination correction of the June HLS reflectance (runs on the pod).

hls_fetch.py stores, per HLS granule, the mean surface reflectance of every level 18 cell (33 m)
of the AOI. That reflectance still carries the terrain's illumination at the overpass: a slope
facing away from the sun reads dark, one facing it bright. The engine lights its terrain itself
(n . l), so the albedo pages must not carry it twice.

Per granule:
  sun      solar position at the granule's acquisition time (NOAA solar equations, Meeus),
           as a direction in Earth-centred coordinates (the same for every cell); checked
           against the granule's STAC `view:sun_azimuth`.
  terrain  lidar heights of terrain v4 at level 18 cell centres (the albedo grid), positions on
           the WGS84 ellipsoid; the surface normal from central differences of the positions.
  cos i    normal . sun; cos sz = up . sun (up = the geodetic normal of the cell).
  shadow   self shadow (cos i <= 0.05) or cast shadow: a march toward the sun over the height
           grid (with a 6 km margin outside the AOI) finds terrain above the ray.
Correction (C-correction, Teillet et al. 1982): rho_c = rho (cos sz + C) / (cos i + C).
C = b / m from rho = m cos i + b, fitted per band and per community (ecology field v2, pure
natural cells: top share >= 0.9, NLCD not developed or cultivated) on the 2020 to 2022
granules, unshadowed. A community with too few cells takes the C of all natural cells (pooled
over communities the slope is negative, so that means uncorrected); C = b / m below C_MIN (an
intercept at or below 0) is clamped to C_MIN; a community whose slope m is not positive (no measurable illumination effect: vegetation density follows
aspect, canopies are not Lambertian) is left uncorrected. SCS+C (Soenen et al. 2005) was
tried first: its numerator cos(slope) cos sz keeps a correlation with cos i through the slope,
so the held-out test cannot reach 0 with it. Shadowed observations are dropped (a cell shadowed in every granule keeps its
uncorrected median).

Validation (held out): on the 2023 granules, per community and band, the correlation of
reflectance with cos i before and after the correction (cells pooled across granules), and for
the Olympus quartzite (rock1's test: barren cells of the Olympus west face) the red reflectance
at cos i 0.3 to 0.5 against cos i above 0.85.

Outputs ($STW_DATA/derived/terrain/albedo/hls-june/):
  composite_topo.npz   same layout as composite.npz, corrected
  topo.json            C per community and band, validation, sun checks
Usage (pod): /workspace/venv-pipe/bin/python -I hls_topo.py
"""
import json
import os
import struct
import sys
import time
from pathlib import Path

import numpy as np
from scipy.ndimage import map_coordinates

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_albedo as BA  # noqa: E402
from build_pages import cell_latlon  # noqa: E402

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
HLS = STW / "derived/terrain/albedo" / f"hls-{os.environ.get('STW_HLS_SEASON', 'june')}"  # terrain-0034: july too
HEIGHTS = STW / "derived/terrain/v4/L18.pages"
FIELD = STW / "derived/ecology/field/v2/S18.pages"
MARGIN = 192  # cells (6.3 km) of terrain outside the AOI that can cast shadows into it
A_WGS, F_WGS = 6378137.0, 1 / 298.257223563
E2 = F_WGS * (2 - F_WGS)
SELF_SHADOW = 0.05
PURE = 0.9
MIN_CELLS = 2000  # observations for a community in the held-out table
MIN_FIT = 300  # observations to fit a community's own C
C_MIN = 0.02
FACTOR_MAX = 4.0
OLYMPUS = (40.640, 40.672, -111.790, -111.770)  # lat0, lat1, lon0, lon1: the west face


# ---------------------------------------------------------------- sun


def sun_ecef(when):
    """Unit vector toward the sun in Earth-centred, Earth-fixed coordinates at UTC `when`
    (numpy datetime64): NOAA's declination and equation of time (Meeus), subsolar point."""
    t = (when - np.datetime64("2000-01-01T12:00:00")) / np.timedelta64(1, "D")
    jc = t / 36525.0
    l0 = np.radians((280.46646 + jc * (36000.76983 + jc * 0.0003032)) % 360)
    m = np.radians(357.52911 + jc * (35999.05029 - 0.0001537 * jc))
    e = 0.016708634 - jc * (0.000042037 + 0.0000001267 * jc)
    c = np.sin(m) * (1.914602 - jc * (0.004817 + 0.000014 * jc)) + np.sin(2 * m) * (0.019993 - 0.000101 * jc) + np.sin(3 * m) * 0.000289
    true_l = l0 + np.radians(c)
    om = np.radians(125.04 - 1934.136 * jc)
    lam = true_l - np.radians(0.00569 + 0.00478 * np.sin(om))
    eps0 = 23 + (26 + (21.448 - jc * (46.815 + jc * (0.00059 - jc * 0.001813))) / 60) / 60
    eps = np.radians(eps0 + 0.00256 * np.cos(om))
    decl = np.arcsin(np.sin(eps) * np.sin(lam))
    y = np.tan(eps / 2) ** 2
    eqt = 4 * np.degrees(y * np.sin(2 * l0) - 2 * e * np.sin(m) + 4 * e * y * np.sin(m) * np.cos(2 * l0)
                         - 0.5 * y * y * np.sin(4 * l0) - 1.25 * e * e * np.sin(2 * m))  # minutes
    day_min = ((when - when.astype("datetime64[D]")) / np.timedelta64(1, "s")) / 60.0
    sub_lon = np.radians(-(day_min + eqt - 720.0) / 4.0)
    return np.array([np.cos(decl) * np.cos(sub_lon), np.cos(decl) * np.sin(sub_lon), np.sin(decl)])


def enu(lat, lon):
    la, lo = np.radians(lat), np.radians(lon)
    e = np.array([-np.sin(lo), np.cos(lo), 0.0])
    n = np.array([-np.sin(la) * np.cos(lo), -np.sin(la) * np.sin(lo), np.cos(la)])
    u = np.array([np.cos(la) * np.cos(lo), np.cos(la) * np.sin(lo), np.sin(la)])
    return e, n, u


# ---------------------------------------------------------------- terrain


def read_heights(face, i0, j0, ni, nj):
    """Level 18 heights (m) of cells [i0, i0 + ni) x [j0, j0 + nj), from the v4 pages."""
    with open(HEIGHTS, "rb") as fh:
        assert fh.read(8) == b"STWTPG01"
        level, n, side = struct.unpack("<III", fh.read(12))
        assert level == 18
        dirs = [struct.unpack("<IIIffff", fh.read(28)) for _ in range(n)]
        base = fh.tell()
        out = np.full((nj, ni), np.nan)
        for q, (f, pi, pj, lo, scale, _a, _b) in enumerate(dirs):
            if f != face or not (i0 - 64 < pi * 64 < i0 + ni and j0 - 64 < pj * 64 < j0 + nj):
                continue
            fh.seek(base + q * side * side * 2)
            p = lo + scale * np.frombuffer(fh.read(side * side * 2), "<u2").reshape(side, side).astype(np.float64)
            p = p[2:-2, 2:-2]
            a0, b0 = pi * 64 - i0, pj * 64 - j0
            sa, sb = slice(max(a0, 0), min(a0 + 64, ni)), slice(max(b0, 0), min(b0 + 64, nj))
            out[sb, sa] = p[sb.start - b0:sb.stop - b0, sa.start - a0:sa.stop - a0]
    return out


def geometry(face, i0, j0, ni, nj):
    """Heights, ECEF positions, unit normals and geodetic up of a cell block."""
    H = read_heights(face, i0, j0, ni, nj)
    bad = np.isnan(H)
    if bad.any():  # outside the level 18 pages (none expected near the AOI): nearest filled
        from scipy.ndimage import distance_transform_edt
        _, (rr, cc) = distance_transform_edt(bad, return_indices=True)
        H = H[rr, cc]
    ii, jj = np.meshgrid(i0 + np.arange(ni), j0 + np.arange(nj))
    lat, lon = cell_latlon(face, 18, ii, jj)
    la, lo = np.radians(lat), np.radians(lon)
    N = A_WGS / np.sqrt(1 - E2 * np.sin(la) ** 2)
    P = np.stack([(N + H) * np.cos(la) * np.cos(lo), (N + H) * np.cos(la) * np.sin(lo), (N * (1 - E2) + H) * np.sin(la)], axis=-1)
    up = np.stack([np.cos(la) * np.cos(lo), np.cos(la) * np.sin(lo), np.sin(la)], axis=-1)
    di = np.zeros_like(P)
    dj = np.zeros_like(P)
    di[:, 1:-1] = P[:, 2:] - P[:, :-2]
    di[:, 0], di[:, -1] = P[:, 1] - P[:, 0], P[:, -1] - P[:, -2]
    dj[1:-1] = P[2:] - P[:-2]
    dj[0], dj[-1] = P[1] - P[0], P[-1] - P[-2]
    n = np.cross(di, dj)
    n /= np.linalg.norm(n, axis=-1, keepdims=True)
    n = np.where((n * up).sum(-1, keepdims=True) < 0, -n, n)
    return H, P, n, up, lat, lon


def cast_shadow(H, P, sun, step_cells):
    """True where terrain between the cell and the sun rises above the sun ray."""
    nj, ni = H.shape
    cj, ci = nj // 2, ni // 2
    Ei = (P[cj, ci + 1] - P[cj, ci - 1]) / 2
    Ej = (P[cj + 1, ci] - P[cj - 1, ci]) / 2
    upc = P[cj, ci] / np.linalg.norm(P[cj, ci])
    s_t = sun - (sun @ upc) * upc  # horizontal part of the sun direction
    a, b = np.linalg.lstsq(np.stack([Ei, Ej], axis=1), s_t, rcond=None)[0]
    g = np.array([a, b]) / np.hypot(a, b)  # grid direction toward the sun, cells
    metres = np.linalg.norm(g[0] * Ei + g[1] * Ej)  # metres per unit step
    tan_e = (sun @ upc) / np.linalg.norm(s_t)
    relief = np.nanmax(H) - np.nanmin(H)
    k_max = int(np.ceil(relief / (metres * tan_e * step_cells))) + 1
    jj, ii = np.mgrid[0:nj, 0:ni].astype(np.float64)
    shade = np.zeros(H.shape, bool)
    for k in range(1, k_max + 1):
        d = k * step_cells
        hk = map_coordinates(H, [jj + d * g[1], ii + d * g[0]], order=1, mode="nearest")
        shade |= hk > H + d * metres * tan_e
    return shade, float(np.degrees(np.arctan(tan_e))), k_max


# ---------------------------------------------------------------- main


def main():
    t0 = time.time()
    z = np.load(HLS / "composite.npz")
    g = {k: int(z[k]) for k in ("ci0", "cj0", "ni", "nj")}
    items = json.loads((HLS / "items.json").read_text())
    stac_az = {}
    if (HLS / "items_full.json").exists():
        stac_az = json.loads((HLS / "items_full.json").read_text())
    ni, nj, M = g["ni"], g["nj"], MARGIN
    Hm, Pm, nm, upm, latm, lonm = geometry(4, g["ci0"] - M, g["cj0"] - M, ni + 2 * M, nj + 2 * M)
    inner = (slice(M, M + nj), slice(M, M + ni))
    n, up = nm[inner].reshape(-1, 3), upm[inner].reshape(-1, 3)
    cos_slope = (n * up).sum(-1)
    lat, lon = latm[inner], lonm[inner]
    print(f"terrain: relief {np.nanmax(Hm) - np.nanmin(Hm):.0f} m, median slope {np.degrees(np.median(np.arccos(np.clip(cos_slope, -1, 1)))):.1f} deg ({time.time() - t0:.0f} s)", flush=True)

    # communities and natural ground on the same grid (build_albedo's readers)
    BA.FIELD = FIELD
    field = BA.read_field()
    state = np.full((nj, ni), 1023 | (1023 << 10), np.uint32)
    for (f, pi, pj), p in field.items():
        a0, b0 = pi * 64 - g["ci0"], pj * 64 - g["cj0"]
        state[b0:b0 + 64, a0:a0 + 64] = p
    c0 = (state & 1023).astype(np.int64).ravel()
    w0 = (((state >> 20) & 255) / 255.0).ravel()
    human = np.isin(BA.nlcd_at(lat, lon), BA.HUMAN).ravel()
    pure = (c0 < 1022) & (w0 >= PURE) & ~human
    natural = (c0 < 1022) & ~human

    # observations per granule
    ncell = ni * nj
    obs, suns, years, meta = [], [], [], []
    shadow_cache = {}
    for it in items:
        path = HLS / "g" / f"{it['id']}.npz"
        if not path.exists():
            continue
        q = np.load(path)
        if len(q["idx"]) == 0:
            continue
        when = np.datetime64(it["datetime"].rstrip("Z"))
        s = sun_ecef(when)
        key = tuple(np.round(s, 3))  # about 0.06 deg: one shadow map per distinct sun
        if key not in shadow_cache:
            sh, elev, k = cast_shadow(Hm, Pm, s / np.linalg.norm(s), 1.0)
            shadow_cache[key] = (sh[inner].ravel(), elev, k)
        sh, elev, k = shadow_cache[key]
        e_, n_, u_ = enu(float(lat.mean()), float(lon.mean()))
        az = float(np.degrees(np.arctan2(s @ e_, s @ n_)) % 360)
        obs.append((q["idx"].astype(np.int64), q["v"].astype(np.float64) / 1e4, sh))
        suns.append(s)
        years.append(int(it["datetime"][:4]))
        meta.append({"id": it["id"], "sun_elev": round(elev, 2), "sun_az": round(az, 2), "stac_sun_az": stac_az.get(it["id"])})
    print(f"{len(obs)} granules, {len(shadow_cache)} sun positions, elevation {min(m['sun_elev'] for m in meta):.1f} to {max(m['sun_elev'] for m in meta):.1f} deg ({time.time() - t0:.0f} s)", flush=True)

    def cosines(s, idx):
        return n[idx] @ s, up[idx] @ s, cos_slope[idx]

    # ---- fit C per community and band on the training years (pure natural cells, lit)
    rng = np.random.default_rng(22)
    cols = {"ci": [], "rho": [], "comm": []}
    for (idx, v, sh), s, y in zip(obs, suns, years):
        if y == 2023:
            continue
        ci, _, _ = cosines(s, idx)
        ok = pure[idx] & ~sh[idx] & (ci > SELF_SHADOW) & (v[0] > 0)
        sel = np.flatnonzero(ok)
        if len(sel) > 60000:
            sel = rng.choice(sel, 60000, replace=False)
        cols["ci"].append(ci[sel])
        cols["rho"].append(v[:3, sel].T)  # b, g, r
        cols["comm"].append(c0[idx[sel]])
    ci_all = np.concatenate(cols["ci"])
    rho_all = np.concatenate(cols["rho"])
    comm_all = np.concatenate(cols["comm"])

    def fit_c(x, y):
        m, b = np.polyfit(x, y, 1)
        return m, b

    NONE = 1e6  # C so large the factor is 1: no correction

    def c_of(x, y):
        m, b = fit_c(x, y)
        if m <= 1e-5:
            return NONE  # no measurable illumination effect
        return max(b / m, C_MIN)  # b <= 0: steeper than a cosine, correct fully

    C_all = np.array([c_of(ci_all, rho_all[:, k]) for k in range(3)])
    names = {}
    import csv
    with open(BA.COMMUNITIES) as fh:
        names = {int(r["id"]): r["name"] for r in csv.DictReader(fh)}
    C = {}
    table = []
    for cm in np.unique(comm_all):
        m_ = comm_all == cm
        row = {"id": int(cm), "name": names.get(int(cm), "?"), "obs": int(m_.sum())}
        if m_.sum() < MIN_FIT:
            C[int(cm)] = C_all
            row["C_bgr"] = "all"
        else:
            cc = [c_of(ci_all[m_], rho_all[m_, k]) for k in range(3)]
            C[int(cm)] = np.array(cc)
            row["C_bgr"] = [round(float(x), 3) if x < NONE else None for x in cc]
        table.append(row)
    print("C (all natural):", C_all.round(3).tolist(), flush=True)
    for row in table:
        print(f"  C {row['id']:3d} {row['name'][:44]:44s} {row['C_bgr']}", flush=True)

    def correct(idx, v, s):
        ci, cz, ca = cosines(s, idx)
        Cc = Ctab[np.minimum(c0[idx], 1023)]  # (n, 3) b g r
        f = cz[:, None] + Cc
        f = f / (np.maximum(ci, SELF_SHADOW)[:, None] + Cc)
        return v[:3].T * np.clip(f, 1 / FACTOR_MAX, FACTOR_MAX), ci

    Ctab = np.tile(C_all, (1024, 1))
    for k, val in C.items():
        Ctab[k] = val

    # ---- validation on 2023 (held out): correlation with cos i per community, before / after
    val = {"ci": [], "raw": [], "cor": [], "comm": [], "lat": [], "lon": []}
    for (idx, v, sh), s, y in zip(obs, suns, years):
        if y != 2023:
            continue
        ok = pure[idx] & ~sh[idx] & (v[0] > 0)
        cor, ci = correct(idx[ok], v[:, ok], s)
        ok2 = ci > SELF_SHADOW
        val["ci"].append(ci[ok2])
        val["raw"].append(v[:3, ok][:, ok2].T)
        val["cor"].append(cor[ok2])
        val["comm"].append(c0[idx[ok]][ok2])
        val["lat"].append(lat.ravel()[idx[ok]][ok2])
        val["lon"].append(lon.ravel()[idx[ok]][ok2])
    V = {k: np.concatenate(x) for k, x in val.items()}
    rows = []
    for cm in np.unique(V["comm"]):
        m_ = V["comm"] == cm
        if m_.sum() < MIN_CELLS:
            continue
        r = {"id": int(cm), "name": names.get(int(cm), "?"), "obs": int(m_.sum())}
        for tag in ("raw", "cor"):
            r[f"corr_{tag}_bgr"] = [round(float(np.corrcoef(V["ci"][m_], V[tag][m_, k])[0, 1]), 3) for k in range(3)]
            r[f"slope_{tag}_red"] = round(float(np.polyfit(V["ci"][m_], V[tag][m_, 2], 1)[0]), 4)
        rows.append(r)
    wsum = sum(r["obs"] for r in rows)
    summary = {t: round(sum(abs(r[f"corr_{t}_bgr"][2]) * r["obs"] for r in rows) / wsum, 3) for t in ("raw", "cor")}
    print("held-out 2023, obs-weighted |corr(red, cos i)|:", summary, flush=True)
    for r in rows:
        print(f"  {r['id']:3d} {r['name'][:44]:44s} n {r['obs']:8d} red corr {r['corr_raw_bgr'][2]:+.3f} -> {r['corr_cor_bgr'][2]:+.3f}", flush=True)
    # Olympus quartzite (barren cells of the west face, any share), red, every year
    la0, la1, lo0, lo1 = OLYMPUS
    barren = [k for k, nm in names.items() if nm.startswith("Barren")]
    ocell = ((lat >= la0) & (lat <= la1) & (lon >= lo0) & (lon <= lo1)).ravel() & np.isin(c0, barren) & ~human
    O = {"ci": [], "raw": [], "cor": [], "y": []}
    for (idx, v, sh), s, y in zip(obs, suns, years):
        ok = ocell[idx] & ~sh[idx] & (v[0] > 0)
        cor, ci = correct(idx[ok], v[:, ok], s)
        O["ci"].append(ci)
        O["raw"].append(v[2, ok])
        O["cor"].append(cor[:, 2])
        O["y"].append(np.full(ok.sum(), y))
    O = {k: np.concatenate(x) for k, x in O.items()}
    oly = {}
    for tag in ("raw", "cor"):
        for yr, ys in (("2020-2022", O["y"] != 2023), ("2023", O["y"] == 2023)):
            lo_ = ys & (O["ci"] >= 0.3) & (O["ci"] <= 0.5)
            hi_ = ys & (O["ci"] > 0.85)
            oly[f"{tag} {yr}"] = {"red_cos_i_0.3_0.5": round(float(np.median(O[tag][lo_])), 4) if lo_.any() else None,
                                  "red_cos_i_gt_0.85": round(float(np.median(O[tag][hi_])), 4) if hi_.any() else None,
                                  "n_low": int(lo_.sum()), "n_high": int(hi_.sum()),
                                  "corr_cos_i": round(float(np.corrcoef(O["ci"][ys], O[tag][ys])[0, 1]), 3) if ys.sum() > 10 else None}
    print("Olympus barren red:", json.dumps(oly), flush=True)

    # ---- corrected composite (median of lit observations per cell)
    res = {}
    for split, sel in (("train", lambda y: y != 2023), ("y2023", lambda y: y == 2023)):
        ids = [q for q, y in enumerate(years) if sel(y)]
        stack = np.zeros((len(ids), 4, ncell), np.float32)
        lit_any = np.zeros(ncell, bool)
        for r_, q in enumerate(ids):
            idx, v, sh = obs[q]
            ok = (v[0] > 0) & ~sh[idx]
            cor, ci = correct(idx[ok], v[:, ok], suns[q])
            ok2 = ci > SELF_SHADOW
            ii = idx[ok][ok2]
            stack[r_, :3, ii] = cor[ok2]  # advanced index first: (n, 3)
            stack[r_, 3, ii] = v[3, ok][ok2]
            lit_any[ii] = True
        stack[stack == 0] = np.nan
        with np.errstate(all="ignore"):
            import warnings
            warnings.simplefilter("ignore")
            med = np.zeros((4, ncell), np.float32)
            step = 1 << 18
            for s0 in range(0, ncell, step):
                med[:, s0:s0 + step] = np.nanmedian(stack[:, :, s0:s0 + step], axis=0)
        base = z[f"{split}_bgrn"].reshape(4, ncell).astype(np.float32) / 1e4
        fb = ~np.isfinite(med[0]) & (base[0] > 0)  # shadowed in every granule: uncorrected
        med[:, fb] = base[:, fb]
        med = np.where(np.isfinite(med), med, 0)
        res[f"{split}_bgrn"] = np.clip(np.round(med * 1e4), 0, 65535).astype(np.uint16).reshape(4, nj, ni)
        res[f"{split}_nobs"] = np.isfinite(stack[:, 0]).sum(axis=0).astype(np.uint16).reshape(nj, ni)
        print(f"composite {split}: {len(ids)} granules, {fb.sum()} cells kept uncorrected (always shadowed)", flush=True)
    np.savez_compressed(HLS / "composite_topo.npz", **res, **{k: np.array(v) for k, v in g.items()})
    (HLS / "topo.json").write_text(json.dumps({
        "method": "SCS+C per band per community (pure natural cells, 2020-2022), cast shadow from lidar v4 level 18",
        "C_all_bgr": C_all.round(4).tolist(), "C": table, "heldout_2023": rows, "heldout_abs_corr_red_weighted": summary,
        "olympus_barren_red": oly, "granules": meta, "seconds": round(time.time() - t0)}, indent=1))
    print(f"done in {time.time() - t0:.0f} s", flush=True)


if __name__ == "__main__":
    main()
