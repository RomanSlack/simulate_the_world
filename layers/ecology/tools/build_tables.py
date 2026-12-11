"""ecology-0003: community, succession (structure) and composition tables for the Dive AOI, plot
reference sets for ecology/composition_bc_ratio and ecology/size_ks_ratio, and the measured
un-humaning checks. Reads only what the fetch_*.py and clip_rasters.py scripts saved.

    /data/stw/tools/venv-eco/bin/python -I layers/ecology/tools/build_tables.py

Writes (small, in git):  layers/ecology/data/{communities,succession,composition,ecosites,
                         plot_baselines,species}.csv and manifest.json
Writes (data, not git):  $STW_DATA/refs/ecology/{public,heldout}/{fia_plots,fia_trees,aim_plots,
                         fia_understory}.csv and $STW_DATA/derived/ecology/
"""
import hashlib
import json
import subprocess
import sys
import zipfile
from itertools import combinations
from pathlib import Path

import numpy as np
import pandas as pd
import rasterio
from pyproj import Transformer

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bps_docs  # noqa: E402
import taxa  # noqa: E402
from common import AOI, DERIVED, ECO_RAW, MANIFEST, RAW, STW, TABLES  # noqa: E402

AOID = DERIVED / "aoi"
REFS = STW / "refs" / "ecology"
LUT = RAW / "landfire" / "models" / "LF16_BPS.csv"
REFCON = RAW / "landfire" / "models" / "refcon_conus_aug2020.zip"
PX_KM2 = 900e-6
MILE_PX = 54           # 1 mile = 1609 m = 53.6 px of 30 m: the FIA perturbation radius
PURITY_MIN = 0.5       # plot kept for a community if >= 50% of its 1-mile disc is that BpS
MIN_TREES_KS = 5       # plots with fewer live trees are left out of the size baseline
HELDOUT_PCT = 30       # whole 0.25-degree cells held out, by hash
FLAT_DEG = 5.0


def heldout(lon, lat):
    key = f"{int(np.floor(lon / 0.25))},{int(np.floor(lat / 0.25))}".encode()
    return int(hashlib.sha256(key).hexdigest()[:8], 16) % 100 < HELDOUT_PCT


# ----------------------------------------------------------------------------- rasters
def load_aoi():
    r = {}
    for k in ("bps", "nlcd", "mukey", "elev"):
        with rasterio.open(AOID / f"{k}.tif") as s:
            r[k] = s.read(1)
            tr, crs = s.transform, s.crs
    h, w = r["bps"].shape
    cols, rows = np.meshgrid(np.arange(w) + 0.5, np.arange(h) + 0.5)
    x = tr.c + tr.a * cols
    y = tr.f + tr.e * rows
    t = Transformer.from_crs(crs, "EPSG:4326", always_xy=True)
    lon, lat = t.transform(x, y)
    r["aoi"] = (lon >= AOI[0]) & (lon <= AOI[2]) & (lat >= AOI[1]) & (lat <= AOI[3])
    # grid azimuth of true north, for the Albers meridian convergence correction of aspect
    x2, y2 = Transformer.from_crs("EPSG:4326", crs, always_xy=True).transform(lon, lat + 0.001)
    r["north_grid_az"] = np.degrees(np.arctan2(x2 - x, y2 - y))
    e = r["elev"].astype(np.float64)
    dzdx = np.gradient(e, axis=1) / 30.0
    dzdy = -np.gradient(e, axis=0) / 30.0
    r["slope"] = np.degrees(np.arctan(np.hypot(dzdx, dzdy)))
    az_grid = np.degrees(np.arctan2(-dzdx, -dzdy))
    r["aspect"] = (az_grid - r["north_grid_az"]) % 360.0
    r["tr"], r["crs"] = tr, crs
    return r


def aspect_class(slope, aspect):
    c = np.full(slope.shape, "flat", dtype=object)
    s = slope >= FLAT_DEG
    a = aspect
    c[s & ((a >= 315) | (a < 45))] = "N"
    c[s & (a >= 45) & (a < 135)] = "E"
    c[s & (a >= 135) & (a < 225)] = "S"
    c[s & (a >= 225) & (a < 315)] = "W"
    return c


def lut():
    d = pd.read_csv(LUT)
    d = d[d.VALUE > 0]
    rc = pd.read_csv(zipfile.ZipFile(REFCON).open("LANDFIRE_CONUS_Reference_Condition_Table_August_2020.csv"),
                     encoding="latin1")
    return d, rc


# ----------------------------------------------------------------------------- soils
def load_sda(prefix):
    rows, cols = [], None
    for f in sorted((ECO_RAW / "sda").glob(f"{prefix}_*.json")):
        t = json.loads(f.read_text()).get("Table")
        if not t:
            continue
        cols = t[0]
        rows += t[1:]
    return pd.DataFrame(rows, columns=cols)


def components():
    d = load_sda("components")
    d["comppct_r"] = pd.to_numeric(d.comppct_r).fillna(0)
    # one ecosite per component: prefer a current NRCS site with an id
    d["_rank"] = d.ecoclasstypename.fillna("").str.contains("NRCS").astype(int) * 2 + d.ecoclassid.notna()
    d = d.sort_values(["cokey", "_rank"], ascending=[True, False]).drop_duplicates("cokey")
    return d.drop(columns="_rank")


# ----------------------------------------------------------------------------- FIA / AIM
def disc_purity(region, val_to_code, rows, cols, codes):
    """Share of the 1-mile disc around each point whose BpS code equals `codes`."""
    yy, xx = np.mgrid[-MILE_PX:MILE_PX + 1, -MILE_PX:MILE_PX + 1]
    disc = (xx ** 2 + yy ** 2) <= MILE_PX ** 2
    out = []
    H, W = region.shape
    for r, c, code in zip(rows, cols, codes):
        r0, r1, c0, c1 = r - MILE_PX, r + MILE_PX + 1, c - MILE_PX, c + MILE_PX + 1
        if r0 < 0 or c0 < 0 or r1 > H or c1 > W:
            out.append(np.nan)
            continue
        win = val_to_code(region[r0:r1, c0:c1])[disc]
        out.append(float((win == code).mean()))
    return np.array(out)


def place_points(lon, lat, lutd):
    with rasterio.open(AOID / "region_bps.tif") as s:
        region = s.read(1)
        x, y = Transformer.from_crs("EPSG:4326", s.crs, always_xy=True).transform(lon, lat)
        rows, cols = rasterio.transform.rowcol(s.transform, x, y)
    rows, cols = np.asarray(rows), np.asarray(cols)
    ok = (rows >= 0) & (cols >= 0) & (rows < region.shape[0]) & (cols < region.shape[1])
    val = np.where(ok, region[np.clip(rows, 0, region.shape[0] - 1), np.clip(cols, 0, region.shape[1] - 1)], -9999)
    v2c = dict(zip(lutd.VALUE, lutd.BPS_CODE))
    v2m = dict(zip(lutd.VALUE, lutd.BPS_MODEL))
    code = np.array([v2c.get(int(v), -1) for v in val])
    model = np.array([v2m.get(int(v), "") for v in val])
    vec = np.vectorize(lambda v: v2c.get(int(v), -1), otypes=[np.int64])
    lut_arr = np.full(int(region.max()) + 2, -1, dtype=np.int64)
    for v, c in v2c.items():
        if 0 <= v < lut_arr.size:
            lut_arr[v] = c
    purity = disc_purity(region, lambda a: lut_arr[np.clip(a, 0, lut_arr.size - 1)], rows, cols, code)
    del vec
    return val, code, model, purity


def fia(lutd, aoi_models):
    f = ECO_RAW / "fia"
    plot = pd.read_csv(f / "UT_PLOT.csv", usecols=["CN", "STATECD", "UNITCD", "COUNTYCD", "PLOT", "INVYR",
                                                    "LAT", "LON", "ELEV", "PLOT_STATUS_CD", "MEASYEAR"], low_memory=False)
    W, S, E, N = -113.6, 39.3, -110.5, 41.9
    plot = plot[(plot.LON > W) & (plot.LON < E) & (plot.LAT > S) & (plot.LAT < N) & (plot.INVYR < 9999)]
    plot = plot.sort_values("INVYR").drop_duplicates(["STATECD", "UNITCD", "COUNTYCD", "PLOT"], keep="last")
    plot = plot[plot.PLOT_STATUS_CD == 1].copy()
    val, code, model, purity = place_points(plot.LON.values, plot.LAT.values, lutd)
    plot["bps_value"], plot["bps_code"], plot["model_code"], plot["purity"] = val, code, model, purity
    cond = pd.read_csv(f / "UT_COND.csv", usecols=["PLT_CN", "CONDID", "COND_STATUS_CD", "CONDPROP_UNADJ",
                                                   "FORTYPCD", "STDAGE"], low_memory=False)
    cond = cond[cond.PLT_CN.isin(plot.CN)]
    fp = cond[cond.COND_STATUS_CD == 1].groupby("PLT_CN").CONDPROP_UNADJ.sum()
    plot["forest_prop"] = plot.CN.map(fp).fillna(0)
    dom = cond[cond.COND_STATUS_CD == 1].sort_values("CONDPROP_UNADJ").drop_duplicates("PLT_CN", keep="last")
    plot["fortypcd"] = plot.CN.map(dom.set_index("PLT_CN").FORTYPCD)
    plot["stdage"] = plot.CN.map(dom.set_index("PLT_CN").STDAGE)
    tree = pd.read_csv(zipfile.ZipFile(f / "UT_TREE.zip").open("UT_TREE.csv"),
                       usecols=["PLT_CN", "CONDID", "STATUSCD", "SPCD", "DIA", "HT", "ACTUALHT", "TPA_UNADJ"],
                       low_memory=False)
    tree = tree[tree.PLT_CN.isin(plot.CN) & (tree.STATUSCD == 1) & tree.DIA.notna() & tree.TPA_UNADJ.notna()].copy()
    sp = pd.read_csv(f / "ENTIRE_REF_SPECIES.csv", usecols=["SPCD", "SPECIES_SYMBOL", "GENUS", "SPECIES",
                                                            "COMMON_NAME"], low_memory=False)
    sp["sci_name"] = sp.GENUS.fillna("") + " " + sp.SPECIES.fillna("")
    tree = tree.merge(sp[["SPCD", "SPECIES_SYMBOL", "sci_name", "COMMON_NAME"]], on="SPCD", how="left")
    tree["ba_ft2ac"] = tree.TPA_UNADJ * 0.005454154 * tree.DIA ** 2
    tree["height_m"] = tree.HT * 0.3048
    tree["dbh_cm"] = tree.DIA * 2.54
    veg = pd.read_csv(f / "UT_P2VEG_SUBPLOT_SPP.csv", low_memory=False)
    veg = veg[veg.PLT_CN.isin(plot.CN)]
    return plot, tree, veg


def aim(lutd):
    feats = []
    for p in sorted((ECO_RAW / "aim").glob("species_*.json")):
        for ft in json.loads(p.read_text())["features"]:
            a = ft["attributes"]
            g = ft.get("geometry") or {}
            a["lon"], a["lat"] = g.get("x"), g.get("y")
            feats.append(a)
    d = pd.DataFrame(feats)
    d = d[d.lon.notna()]
    d["DateVisited"] = pd.to_numeric(d.DateVisited, errors="coerce")
    # PlotID is only unique within a project: a plot is a location (about 10 m), keep its last visit
    d["loc"] = d.lon.round(4).astype(str) + "," + d.lat.round(4).astype(str)
    last = d.groupby("loc").DateVisited.max()
    d = d[d.DateVisited == d["loc"].map(last)]
    d["sym"] = d.CurrentPLANTSCode.fillna(d.Species)
    pts = d.drop_duplicates("PrimaryKey")[["PrimaryKey", "PlotID", "lon", "lat", "DateVisited"]].copy()
    val, code, model, purity = place_points(pts.lon.values, pts.lat.values, lutd)
    pts["bps_value"], pts["bps_code"], pts["model_code"], pts["purity"] = val, code, model, purity
    return d, pts


# ----------------------------------------------------------------------------- statistics
def bray_curtis(a, b):
    s = a.sum() + b.sum()
    return float(np.abs(a - b).sum() / s) if s > 0 else np.nan


def pairwise_bc(mat):
    """mat: plots x species (relative abundances). Mean, median, p25, p75 of pairwise BC."""
    v = [bray_curtis(mat[i], mat[j]) for i, j in combinations(range(len(mat)), 2)]
    v = np.array([x for x in v if not np.isnan(x)])
    if v.size == 0:
        return {}
    return {"mean": v.mean(), "median": np.median(v), "p25": np.percentile(v, 25), "p75": np.percentile(v, 75),
            "pairs": int(v.size)}


def wks(x1, w1, x2, w2):
    """Two-sample Kolmogorov-Smirnov distance between weighted samples."""
    allx = np.sort(np.concatenate([x1, x2]))
    def cdf(x, w):
        o = np.argsort(x)
        cw = np.cumsum(w[o]) / w.sum()
        return np.concatenate([[0], cw])[np.searchsorted(x[o], allx, side="right")]
    return float(np.max(np.abs(cdf(x1, w1) - cdf(x2, w2))))


def weighted_q(x, w, q):
    o = np.argsort(x)
    cw = np.cumsum(w[o]) / w.sum()
    return float(np.interp(q, cw, x[o]))


def stratum_of(h, sym):
    """PLANTS growth habit (first listed) to the placement strata; NRCS group codes by letter."""
    g = {"2GP": "graminoid", "2GA": "graminoid", "2FP": "forb", "2FA": "forb", "2SD": "shrub", "2SHRUB": "shrub",
         "2TREE": "tree", "2TD": "tree", "2TE": "tree", "CONIFER": "tree"}
    if sym in g:
        return g[sym]
    if not isinstance(h, str):
        return "unknown"
    h = h.split(",")[0].strip().lower()
    return {"tree": "tree", "shrub": "shrub", "subshrub": "shrub", "graminoid": "graminoid", "forb/herb": "forb",
            "vine": "forb", "lichenous": "nonvascular", "nonvascular": "nonvascular"}.get(h, h)


# ----------------------------------------------------------------------------- main
def main():
    TABLES.mkdir(parents=True, exist_ok=True)
    lutd, rc = lut()
    r = load_aoi()
    aoi = r["aoi"]
    bps = r["bps"]
    v2c = dict(zip(lutd.VALUE, lutd.BPS_CODE))
    v2m = dict(zip(lutd.VALUE, lutd.BPS_MODEL))
    code = np.vectorize(lambda v: v2c.get(int(v), -9999), otypes=[np.int64])(bps)
    water = code == 11
    land = aoi & ~water & (bps > 0)
    land_km2 = land.sum() * PX_KM2
    aoi_km2 = aoi.sum() * PX_KM2
    model = np.vectorize(lambda v: str(v2m.get(int(v), "")), otypes=[object])(bps)
    model = np.where(np.isin(code, [11, 12, 31]), code.astype(str), model)
    asp = aspect_class(r["slope"], r["aspect"])
    print(f"AOI {aoi_km2:.1f} km2, land {land_km2:.1f} km2, water {(aoi & water).sum() * PX_KM2:.1f} km2")

    # ---------------- community table
    df = pd.DataFrame({"model": model[land], "value": bps[land], "code": code[land], "elev": r["elev"][land],
                       "slope": r["slope"][land], "asp": asp[land], "mukey": r["mukey"][land],
                       "nlcd": r["nlcd"][land]})
    names = lutd.drop_duplicates("BPS_MODEL").set_index("BPS_MODEL")
    rows = []
    for m, g in df.groupby("model"):
        row = {"model_code": m, "bps_code": int(g.code.iloc[0]), "values": ";".join(str(v) for v in sorted(g.value.unique())),
               "aoi_km2": round(len(g) * PX_KM2, 3), "pct_land": round(100 * len(g) / land.sum(), 3)}
        if m in names.index:
            n = names.loc[m]
            row.update({"name": n.BPS_NAME, "groupveg": n.GROUPVEG})
        else:
            row.update({"name": "Barren-Rock/Sand/Clay" if m == "31" else ("Snow-Ice" if m == "12" else m),
                        "groupveg": "Barren" if m == "31" else "Other"})
        for a in ("all", "N", "E", "S", "W", "flat"):
            e = g.elev.values if a == "all" else g.elev.values[g.asp.values == a]
            row[f"km2_{a}"] = round(e.size * PX_KM2, 3)
            for q in (5, 50, 95):
                row[f"elev_{a}_p{q}"] = round(float(np.percentile(e, q)), 1) if e.size >= 10 else None
        row["slope_p50"] = round(float(np.median(g.slope)), 1)
        rows.append(row)
    comm = pd.DataFrame(rows).sort_values("aoi_km2", ascending=False)
    rcm = rc.set_index("Model_Code")
    for k in ("FRI_ReplacementFire", "FRI_MixedFire", "FRI_LowFire", "FRI_AllFire", "FRG_New"):
        comm[k.lower()] = comm.model_code.map(rcm[k]) if k in rcm else None

    # ---------------- succession / structure
    srows = []
    doc_missing = []
    for m in comm.model_code:
        if m not in rcm.index:
            continue
        ref = rcm.loc[m]
        try:
            d = bps_docs.parse(m)
        except KeyError:
            doc_missing.append(m)
            d = {"classes": {}, "dominant_species": []}
        comm.loc[comm.model_code == m, "dominant_species"] = ";".join(s[0] for s in d.get("dominant_species", []))
        for L in "ABCDE":
            pct = ref.get(f"Class{L}_ReferencePercent")
            if pd.isna(pct):
                continue
            c = d["classes"].get(L, {})
            srows.append({"model_code": m, "class": L, "label": c.get("label"), "ref_pct": float(pct),
                          "ref_pct_doc": c.get("ref_pct_doc"), "upper_lifeform": c.get("upper_lifeform"),
                          "leaf_form": c.get("leaf_form"), "cover_min_pct": c.get("cover_min"),
                          "cover_max_pct": c.get("cover_max"), "height_min_m": c.get("height_min_m"),
                          "height_max_m": c.get("height_max_m"), "age_start_yr": c.get("age_start_yr"),
                          "age_end_yr": c.get("age_end_yr"), "age_label": c.get("age_label"),
                          "age_label_match": c.get("age_label_match"), "max_tree_size": c.get("max_tree_size"),
                          "indicators": ";".join(f"{s[0]}:{s[2]}" for s in c.get("indicators", [])),
                          "description": c.get("description")})
    # Sparsely vegetated BpS (10010, 10060) have no state-and-transition model: one class,
    # total vegetation cover 0 to 10% (LANDFIRE sparse definition), recorded as such
    for m in comm.model_code:
        if m in ("10010", "10060"):
            srows.append({"model_code": m, "class": "S", "label": "Sparsely vegetated (no model)", "ref_pct": 100.0,
                          "upper_lifeform": "Herb/Shrub", "cover_min_pct": 0.0, "cover_max_pct": 10.0,
                          "description": "LANDFIRE sparsely vegetated systems: total vegetation cover under 10%; "
                                         "no BpS state-and-transition model exists"})
    succ = pd.DataFrame(srows)

    # ---------------- soils: components and ecosites under each community
    comp = components()
    plants = load_sda("coeplants")
    plants["rangeprod"] = pd.to_numeric(plants.rangeprod, errors="coerce")
    plants["forestunprod"] = pd.to_numeric(plants.forestunprod, errors="coerce")
    mk = df.groupby(["model", "mukey"]).size().rename("px").reset_index()
    mk["mukey"] = mk.mukey.astype(str)
    cm = mk.merge(comp, on="mukey", how="left")
    cm["km2"] = cm.px * PX_KM2 * cm.comppct_r / 100.0
    # NRCS map-unit percentages can sum below 100 (minor components not recorded): note it
    mu_sum = comp.groupby("mukey").comppct_r.sum()
    no_eco = cm[cm.ecoclassid.isna()]
    eco = cm[cm.ecoclassid.notna()].groupby(["model", "ecoclassid", "ecoclassname"]).km2.sum().reset_index()
    eco = eco.sort_values(["model", "km2"], ascending=[True, False])
    eco["share_of_community"] = eco.km2 / eco.model.map(comm.set_index("model_code").aoi_km2)
    comm["ecosite_area_share"] = comm.model_code.map(eco.groupby("model").km2.sum()) / comm.aoi_km2
    comm["top_ecosites"] = comm.model_code.map(eco.groupby("model").apply(
        lambda g: ";".join(f"{a}:{b:.2f}" for a, b in zip(g.ecoclassid.head(3), g.share_of_community.head(3)))))

    # ---------------- composition sources
    comp_rows = []

    def add(m, source, metric, sym, name, mean, p10, p90, n, basis):
        comp_rows.append({"model_code": m, "source": source, "metric": metric, "symbol": sym, "sci_name": name,
                          "share_mean": mean, "share_p10": p10, "share_p90": p90, "n_units": n, "basis": basis})

    # (a) SSURGO coeplants rangeprod: reference production composition from the ecological site
    def esd_composition(col, source):
        pl = plants[plants[col] > 0][["cokey", "plantsym", "plantsciname", "plantcomname", col]]
        tot = pl.groupby("cokey")[col].transform("sum")
        pl = pl.assign(share=pl[col] / tot)
        names_ = pl.drop_duplicates("plantsym").set_index("plantsym").plantsciname.fillna(
            pl.drop_duplicates("plantsym").set_index("plantsym").plantcomname)
        for m, g in cm[cm.cokey.isin(pl.cokey)].groupby("model"):
            w = g.groupby("cokey").km2.sum()
            w = w[w > 0]
            if w.empty:
                continue
            sub = pl[pl.cokey.isin(w.index)]
            piv = sub.pivot_table(index="cokey", columns="plantsym", values="share", aggfunc="sum").reindex(w.index).fillna(0)
            ww = w.values / w.sum()
            for s in piv.columns:
                x = piv[s].values
                add(m, source, "production_share", s, names_.get(s), float((x * ww).sum()),
                    weighted_q(x, w.values, 0.1), weighted_q(x, w.values, 0.9), int(len(w)), round(float(w.sum()), 3))
    esd_composition("rangeprod", "ssurgo_esd")
    esd_composition("forestunprod", "ssurgo_esd_forest_understory")

    # (b) FIA trees and understory, (c) AIM species cover: per community over plots placed on it
    plot, tree, veg = fia(lutd, set(comm.model_code))
    plot["heldout"] = [heldout(a, b) for a, b in zip(plot.LON, plot.LAT)]
    plot["use"] = (plot.purity >= PURITY_MIN) & (plot.forest_prop > 0)
    aimd, aimp = aim(lutd)
    aimp["heldout"] = [heldout(a, b) for a, b in zip(aimp.lon, aimp.lat)]
    aimp["use"] = aimp.purity >= PURITY_MIN

    # native status for every symbol in play
    symnames = {}
    for s, n in zip(plants.plantsym, plants.plantsciname.fillna(plants.plantcomname)):
        symnames.setdefault(s, n)
    for s, n in zip(tree.SPECIES_SYMBOL, tree.sci_name):
        if isinstance(s, str):
            symnames.setdefault(s, n)
    for s, n in zip(aimd.sym, aimd.ScientificName):
        if isinstance(s, str):
            symnames.setdefault(s, n)
    if "VEG_SPCD" in veg:
        for s in veg.VEG_SPCD.dropna().unique():
            symnames.setdefault(s, None)
    for m in comm.model_code:
        pass
    for _, c in succ.iterrows():
        for it in (c.indicators if isinstance(c.indicators, str) else "").split(";"):
            if it:
                symnames.setdefault(it.split(":")[0], None)
    aim_flags = dict(zip(aimd.sym, aimd.Nonnative.astype(str)))
    # names for symbols we only know by code: take any other source's name
    sp_status = taxa.classify({k: v for k, v in symnames.items() if isinstance(k, str)}, aim_flags)
    status = dict(zip(sp_status.symbol, sp_status.status))
    native = {s for s, st in status.items() if st in ("native", "group", "genus")}
    habit = dict(zip(sp_status.symbol, sp_status.growth_habit))
    symnames.update({k: v for k, v in zip(sp_status.symbol, sp_status.sci_name) if isinstance(v, str)})

    # FIA per plot composition
    ref_tables = {}
    tp = tree.groupby(["PLT_CN", "SPECIES_SYMBOL"]).agg(ba=("ba_ft2ac", "sum"), tpa=("TPA_UNADJ", "sum")).reset_index()
    tp = tp[tp.SPECIES_SYMBOL.isin(native)]
    ref_tables["fia_trees"] = tree[tree.PLT_CN.isin(plot.CN)][["PLT_CN", "SPECIES_SYMBOL", "sci_name", "DIA", "dbh_cm",
                                                               "HT", "height_m", "TPA_UNADJ", "ba_ft2ac"]]
    base_rows = []
    for m in comm.model_code:
        pm = plot[(plot.model_code == m) & plot.use]
        if len(pm) == 0:
            continue
        sub = tp[tp.PLT_CN.isin(pm.CN)]
        for metric, col in (("basal_area_share", "ba"), ("density_share", "tpa")):
            piv = sub.pivot_table(index="PLT_CN", columns="SPECIES_SYMBOL", values=col, aggfunc="sum").fillna(0)
            piv = piv[piv.sum(axis=1) > 0]
            if piv.empty:
                continue
            rel = piv.div(piv.sum(axis=1), axis=0)
            for s in rel.columns:
                x = rel[s].values
                add(m, "fia_trees", metric, s, symnames.get(s), float(x.mean()), float(np.percentile(x, 10)),
                    float(np.percentile(x, 90)), int(len(rel)), int(len(rel)))
            for part, msk in (("public", ~pm.set_index("CN").heldout.reindex(rel.index).values),
                              ("heldout", pm.set_index("CN").heldout.reindex(rel.index).values)):
                st = pairwise_bc(rel.values[msk])
                if st:
                    base_rows.append({"model_code": m, "metric": f"bc_fia_{metric}", "split": part,
                                      "n_plots": int(msk.sum()), **st})
        # size distributions: plot-to-plot weighted KS of height and DBH
        for var in ("height_m", "dbh_cm"):
            tt = tree[tree.PLT_CN.isin(pm.CN) & tree[var].notna() & tree.SPECIES_SYMBOL.isin(native)]
            groups = [(k, g) for k, g in tt.groupby("PLT_CN") if len(g) >= MIN_TREES_KS]
            for part in ("public", "heldout"):
                hs = pm.set_index("CN").heldout
                gg = [(k, g) for k, g in groups if bool(hs[k]) == (part == "heldout")]
                v = [wks(a[1][var].values, a[1].TPA_UNADJ.values, b[1][var].values, b[1].TPA_UNADJ.values)
                     for a, b in combinations(gg, 2)]
                if v:
                    v = np.array(v)
                    base_rows.append({"model_code": m, "metric": f"ks_fia_{var}", "split": part, "n_plots": len(gg),
                                      "mean": v.mean(), "median": np.median(v), "p25": np.percentile(v, 25),
                                      "p75": np.percentile(v, 75), "pairs": int(v.size)})
        # understory cover per plot (P2VEG), mean over subplots
        if "VEG_SPCD" in veg:
            vv = veg[veg.PLT_CN.isin(pm.CN) & veg.VEG_SPCD.isin(native)]
            if len(vv):
                cov = vv.groupby(["PLT_CN", "VEG_SPCD"]).COVER_PCT.sum().unstack(fill_value=0)
                rel = cov.div(cov.sum(axis=1), axis=0)
                for s in rel.columns:
                    x = rel[s].values
                    add(m, "fia_understory", "cover_share", s, symnames.get(s), float(x.mean()),
                        float(np.percentile(x, 10)), float(np.percentile(x, 90)), int(len(rel)), int(len(rel)))

    # AIM per plot relative cover over native species
    ad = aimd.copy()
    ad["AH_SpeciesCover"] = pd.to_numeric(ad.AH_SpeciesCover, errors="coerce").fillna(0)
    tot = ad.groupby("PrimaryKey").AH_SpeciesCover.sum()
    nat_cov = ad[ad.sym.isin(native)].groupby("PrimaryKey").AH_SpeciesCover.sum()
    aimp["introduced_cover_share"] = 1 - aimp.PrimaryKey.map(nat_cov).fillna(0) / aimp.PrimaryKey.map(tot).replace(0, np.nan)
    for m in comm.model_code:
        pm = aimp[(aimp.model_code == m) & aimp.use]
        if len(pm) == 0:
            continue
        sub = ad[ad.PrimaryKey.isin(pm.PrimaryKey) & ad.sym.isin(native)]
        piv = sub.pivot_table(index="PrimaryKey", columns="sym", values="AH_SpeciesCover", aggfunc="sum").fillna(0)
        piv = piv[piv.sum(axis=1) > 0]
        if piv.empty:
            continue
        rel = piv.div(piv.sum(axis=1), axis=0)
        for s in rel.columns:
            x = rel[s].values
            add(m, "aim", "cover_share", s, symnames.get(s), float(x.mean()), float(np.percentile(x, 10)),
                float(np.percentile(x, 90)), int(len(rel)), int(len(rel)))
        ho = pm.set_index("PrimaryKey").heldout.reindex(rel.index).values
        for part, msk in (("public", ~ho), ("heldout", ho)):
            st = pairwise_bc(rel.values[msk])
            if st:
                base_rows.append({"model_code": m, "metric": "bc_aim_cover_share", "split": part,
                                  "n_plots": int(msk.sum()), **st})

    # (d) BpS description dominant species: a list only, no shares (fallback, not "resolved")
    for _, c in comm.iterrows():
        for s in (c.get("dominant_species") or "").split(";") if isinstance(c.get("dominant_species"), str) else []:
            if s:
                add(c.model_code, "bps_dominant", "listed", s, symnames.get(s), None, None, None, None, None)

    compo = pd.DataFrame(comp_rows)
    compo["status"] = compo.symbol.map(status).fillna("unknown")
    # BpS descriptions use generic placeholders (e.g. CONIFER): keep them out of the species check
    placeholder = compo.symbol.str.fullmatch(r"[A-Z]+") & compo.sci_name.isna() & (compo.source == "bps_dominant")
    compo.loc[placeholder & (compo.status == "unknown"), "status"] = "group"
    dropped = compo[~compo.status.isin(["native", "group", "genus"])]
    keep = compo[compo.status.isin(["native", "group", "genus"])].copy()
    keep["sci_name"] = keep.sci_name.fillna(keep.symbol.map(symnames))
    keep["stratum"] = keep.symbol.map(lambda x: stratum_of(habit.get(x), x))
    keep.loc[keep.source == "fia_trees", "stratum"] = "tree"
    # renormalise share columns within (community, source, metric) after dropping non-natives
    for col in ("share_mean",):
        s = keep.groupby(["model_code", "source", "metric"])[col].transform("sum")
        keep["share_mean_renorm"] = np.where(keep.metric == "listed", np.nan, keep[col] / s)
    removed_share = dropped[dropped.metric != "listed"].groupby(["model_code", "source", "metric"]).share_mean.sum()

    # ---------------- resolution and coverage
    has_struct = set(succ.model_code)
    strong = keep[keep.source.isin(["ssurgo_esd", "ssurgo_esd_forest_understory", "fia_trees", "aim"])]
    n_units = strong.groupby(["model_code", "source"]).n_units.max().reset_index()
    ok_src = n_units[((n_units.source.str.startswith("ssurgo")) & (n_units.n_units >= 1)) |
                     (n_units.n_units >= 3)]
    has_comp = set(ok_src.model_code)
    comm["has_structure"] = comm.model_code.isin(has_struct)
    comm["has_composition"] = comm.model_code.isin(has_comp)
    comm["composition_sources"] = comm.model_code.map(ok_src.groupby("model_code").source.apply(lambda s: ";".join(sorted(s))))
    comm["n_fia_plots"] = comm.model_code.map(plot[plot.use].groupby("model_code").size()).fillna(0).astype(int)
    comm["n_aim_plots"] = comm.model_code.map(aimp[aimp.use].groupby("model_code").size()).fillna(0).astype(int)
    comm["nonvegetated"] = comm.model_code.isin(["31", "12"])
    comm["resolved"] = (comm.has_structure & comm.has_composition) | comm.nonvegetated
    cov_all = comm[comm.resolved].aoi_km2.sum() / land_km2 * 100
    cov_veg = comm[comm.resolved & ~comm.nonvegetated].aoi_km2.sum() / comm[~comm.nonvegetated].aoi_km2.sum() * 100

    # ---------------- measured un-humaning checks
    nl = r["nlcd"]
    human = aoi & np.isin(nl, [21, 22, 23, 24, 81, 82])
    veg_bps = ~np.isin(code, [11, 12, 31, -9999])
    human_veg_share = float((human & veg_bps).sum() / human.sum())
    human_by = {}
    for k, cl in (("developed", [21, 22, 23, 24]), ("cultivated", [81, 82])):
        h = aoi & np.isin(nl, cl)
        human_by[k] = {"km2": round(h.sum() * PX_KM2, 2), "vegetated_bps_share": round(float((h & veg_bps).sum() / h.sum()), 5),
                       "water_bps_share": round(float((h & (code == 11)).sum() / h.sum()), 5),
                       "barren_bps_share": round(float((h & (code == 31)).sum() / h.sum()), 5)}
    noeco_names = no_eco.groupby("compname").km2.sum().sort_values(ascending=False)
    human_soils = noeco_names[noeco_names.index.str.contains(r"Urban|Pits|Dump|Made land|Mine|Gravel pit|Cut and fill|Landfill",
                                                              case=False, regex=True)]

    # ---------------- write tables
    comm.to_csv(TABLES / "communities.csv", index=False, float_format="%.4g")
    succ.to_csv(TABLES / "succession.csv", index=False, float_format="%.4g")
    # git copy keeps entries that matter at the 0.2% level; the full table goes to $STW_DATA
    keep.to_csv(DERIVED / "composition_full.csv", index=False)
    small = keep[(keep.metric == "listed") | (keep.share_mean_renorm >= 0.002)]
    small = small.drop(columns=["share_mean"]).rename(columns={"share_mean_renorm": "share"})
    small.sort_values(["model_code", "source", "metric", "share"], ascending=[True, True, True, False]).to_csv(
        TABLES / "composition.csv", index=False, float_format="%.3g")
    eco[eco.km2 >= 0.01].to_csv(TABLES / "ecosites.csv", index=False, float_format="%.4g")
    base = pd.DataFrame(base_rows)
    base.to_csv(TABLES / "plot_baselines.csv", index=False, float_format="%.4g")
    sp_status.to_csv(TABLES / "species.csv", index=False)

    # reference sets (data, not git)
    for part in ("public", "heldout"):
        d = REFS / part
        d.mkdir(parents=True, exist_ok=True)
        pp = plot[plot.heldout == (part == "heldout")]
        pp.to_csv(d / "fia_plots.csv", index=False)
        ref_tables["fia_trees"][ref_tables["fia_trees"].PLT_CN.isin(pp.CN)].to_csv(d / "fia_trees.csv", index=False)
        if "VEG_SPCD" in veg:
            veg[veg.PLT_CN.isin(pp.CN)].to_csv(d / "fia_understory.csv", index=False)
        ap = aimp[aimp.heldout == (part == "heldout")]
        ap.to_csv(d / "aim_plots.csv", index=False)
        aimd[aimd.PrimaryKey.isin(ap.PrimaryKey)].drop(columns=["lon", "lat"]).to_csv(d / "aim_species.csv", index=False)

    git = subprocess.run(["git", "rev-parse", "HEAD"], capture_output=True, text=True, cwd=TABLES).stdout.strip()
    src = [json.loads(x) for x in MANIFEST.read_text().splitlines() if x.strip()]
    intro_out = int(keep[keep.status == "introduced"].symbol.nunique())
    mf = {
        "task": "ecology-0003", "aoi_wgs84": list(AOI), "grid": "LANDFIRE CONUS Albers 30 m (NAD83)",
        "code_commit_at_build": git, "aoi_km2": round(aoi_km2, 2), "land_km2": round(land_km2, 2),
        "water_km2": round(float((aoi & water).sum() * PX_KM2), 2),
        "metrics": {
            "ecology/community_table_coverage_pct": round(cov_all, 3),
            "community_table_coverage_vegetated_only_pct": round(cov_veg, 3),
            "ecology/introduced_species_count": intro_out,
        },
        "un_humaning": {
            "nlcd_developed_or_cultivated_km2": round(human.sum() * PX_KM2, 2),
            "nlcd_developed_or_cultivated_with_vegetated_bps_share": round(human_veg_share, 5),
            "by_class": human_by,
            "ssurgo_components_without_ecosite_km2": round(float(no_eco.km2.sum()), 2),
            "ssurgo_human_made_components_km2": {k: round(float(v), 2) for k, v in human_soils.items()},
            "ssurgo_no_ecosite_top": {k: round(float(v), 2) for k, v in noeco_names.head(15).items()},
            "mapunit_comppct_sum_lt_100": int((mu_sum < 100).sum()),
        },
        "species_dropped_from_composition": {
            "rows": int(len(dropped)), "symbols": sorted(dropped.symbol.unique().tolist())[:200],
            "by_status": dropped.groupby("status").symbol.nunique().to_dict(),
            "max_removed_share_in_a_community_source": round(float(removed_share.max()), 4) if len(removed_share) else 0.0,
        },
        "plots": {
            "fia_region_plots_forested": int(len(plot)), "fia_used_purity_ge_0_5": int(plot.use.sum()),
            "fia_purity_median": round(float(np.nanmedian(plot.purity)), 3),
            "aim_region_plots": int(len(aimp)), "aim_used_purity_ge_0_5": int(aimp.use.sum()),
            "aim_introduced_cover_share_median": round(float(np.nanmedian(aimp.introduced_cover_share)), 4),
            "heldout_rule": f"sha256 of the 0.25-degree cell index, {HELDOUT_PCT}% held out",
        },
        "docs_missing": doc_missing,
        "succession_age_label_mismatch": succ[succ.age_label_match == False].model_code.unique().tolist(),  # noqa: E712
        "sources": src,
    }
    (TABLES / "manifest.json").write_text(json.dumps(mf, indent=1, default=str))
    print(json.dumps({k: mf[k] for k in ("aoi_km2", "land_km2", "metrics", "un_humaning", "plots")}, indent=1, default=str))
    print("communities", len(comm), "succession rows", len(succ), "composition rows", len(keep), "baselines", len(base))


if __name__ == "__main__":
    main()
