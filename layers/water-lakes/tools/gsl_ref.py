"""Great Salt Lake colour reference (task water-lakes-0004).

Fixed, rerunnable pipeline. Stages (run in order, or `all`):

  salinity        Download (once) USGS south-arm brine samples from the Water Quality
                  Portal, keep near-surface samples (depth <= 1 m) at open Gilbert Bay
                  sites, take the per-date median, convert g/L to percent by weight and
                  flag dates inside the natural 13 to 17 percent range (water-lakes
                  Decision 1). Also the per-date median surface chlorophyll a.
  check-polygons  Verify the fixed open-water boxes against the Landsat QA water bit of
                  the lowest-level scene (2022): all water, >= 3 km from non-water.
  scenes          Planetary Computer STAC search: Landsat 8/9 Collection 2 Level-2
                  scenes 2013-04 to 2024-12 that contain every box, matched to the
                  nearest in-range salinity date within 10 days.
  extract         Windowed COG reads (only the boxes, never whole scenes): QA_PIXEL
                  clear-water fraction per box; where >= 95% clear, Rrs = rho_w / pi
                  from SR bands 2, 3, 4 (plus 5 and 7 for diagnostics). Results are
                  appended to $STW_DATA/refs/lakes/gsl_scene_stats.jsonl one scene at a
                  time; a rerun skips scenes already there.
  table           Small public tables in bench/refs/public/lakes/.

Conventions:
  Salinity: USGS reports dissolved solids in g/L (pcode 70305). Percent by weight
  S = (g/L) / (10 rho), with rho(S) the density of NaCl solution at 20 C (CRC Handbook,
  "Concentrative properties of aqueous solutions"), solved by fixed-point iteration.
  GSL brine is about 90% Na and Cl by weight (USGS Circular 913), so the NaCl density
  is a close stand-in (error well under 1% in density). 13 and 17 percent correspond
  to 142 and 191 g/L.
  Rrs: Landsat C2 L2 surface reflectance rho_s = DN * 2.75e-5 - 0.2 (USGS LSDS-1619);
  Rrs = rho_s / pi. L2 SR comes from LaSRC, a land algorithm: over water it applies a
  land aerosol retrieval and no glint or sky-reflection removal, and published
  evaluations (e.g. Pahlevan et al. 2017, Remote Sens. Environ. 190, 289-301) find land
  corrections biased over water; the size here is UNVERIFIED. The table also gives
  a SWIR-offset variant (rho_s minus band 7) as a crude glint and residual-aerosol
  bound; it is a sensitivity, not the reference.

Licences: USGS NWIS / WQP data and Landsat Collection 2 are US public domain.
"""

import argparse
import csv
import hashlib
import json
import math
import os
import statistics as st
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from datetime import date, timedelta

import numpy as np
import requests

DATA = os.environ.get("STW_DATA", "/data/stw")
RAW = os.path.join(DATA, "raw", "lakes", "wqp")
REFS = os.path.join(DATA, "refs", "lakes")
REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
PUB = os.path.join(REPO, "bench", "refs", "public", "lakes")
POLY = json.load(open(os.path.join(PUB, "gsl_open_water_polygons.json")))["polygons"]

WQP = "https://www.waterqualitydata.us/data/Result/search"
WQP_SAL = (WQP + "?statecode=US%3A49&siteType=Lake%2C%20Reservoir%2C%20Impoundment&characteristicName=Salinity"
           "&mimeType=csv&providers=NWIS&dataProfile=resultPhysChem&startDateLo=04-01-2013&startDateHi=12-31-2024")
WQP_CHL = (WQP + "?statecode=US%3A49&siteType=Lake%2C%20Reservoir%2C%20Impoundment"
           "&characteristicName=Chlorophyll%20a%2C%20corrected%20for%20pheophytin"
           "&mimeType=csv&providers=NWIS&dataProfile=resultPhysChem&startDateLo=04-01-2013&startDateHi=12-31-2024")
WQP_SECCHI = (WQP + "?statecode=US%3A49&siteType=Lake%2C%20Reservoir%2C%20Impoundment"
              "&characteristicName=Depth%2C%20Secchi%20disk%20depth"
              "&mimeType=csv&providers=NWIS&dataProfile=resultPhysChem&startDateLo=01-01-2000&startDateHi=12-31-2024")
# Open Gilbert Bay sites (USGS). Excluded: Saltair boat harbor (shore), Farmington Bay,
# the Farmington Bay outflow, the north arm, breach and culvert sites, Spiral Jetty.
SITES = {
    "USGS-405356112205601": "GSL 3510, 6 mi W of Antelope Island",
    "USGS-410422112200001": "GSL 2767, 4 mi W of N tip of Antelope Island",
    "USGS-410644112382601": "GSL 2565, NW of Hat Island",
    "USGS-411116112244401": "GSL 2267, 1 mi NW of Fremont Island",
    "USGS-410323112301901": "GSL 2820, 2 mi E of Carrington Island",
    "USGS-410637112270401": "Gilbert Bay site 410637112270401",
    "USGS-404607112193801": "GSL 4069, 8 mi W of Saltair Marina",
}
SURFACE_MAX_DEPTH_M = 1.0
S_LO, S_HI = 13.0, 17.0
MATCH_DAYS = 10
CLEAR_MIN = 0.95
QC_NIR_MIN = -0.005

STAC = "https://planetarycomputer.microsoft.com/api/stac/v1/search"
TOKEN_URL = "https://planetarycomputer.microsoft.com/api/sas/v1/token/landsat-c2-l2"
BANDS = {"blue": "B2", "green": "B3", "red": "B4", "nir08": "B5", "swir22": "B7"}

# NaCl solution density at 20 C (g/cm^3) vs percent by weight, CRC Handbook.
NACL_WT = [0, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26]
NACL_RHO = [0.9982, 1.0125, 1.0268, 1.0413, 1.0559, 1.0707, 1.0857, 1.1009, 1.1162, 1.1319, 1.1478,
            1.1640, 1.1804, 1.1972]


def g_per_l_to_wt_pct(gl):
    s = gl / 10.0
    for _ in range(30):
        s = gl / (10.0 * float(np.interp(s, NACL_WT, NACL_RHO)))
    return s


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return h.hexdigest()


def fetch(url, path):
    if not os.path.exists(path):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        r = requests.get(url, timeout=600)
        r.raise_for_status()
        open(path, "wb").write(r.content)
    return path


def surface_rows(path):
    for x in csv.DictReader(open(path, encoding="utf-8")):
        if x["MonitoringLocationIdentifier"] not in SITES:
            continue
        dep = x["ActivityDepthHeightMeasure/MeasureValue"] or x["ActivityTopDepthHeightMeasure/MeasureValue"]
        if not dep or float(dep) > SURFACE_MAX_DEPTH_M:
            continue
        try:
            v = float(x["ResultMeasureValue"])
        except ValueError:
            continue
        yield x["ActivityStartDate"], x["MonitoringLocationIdentifier"], v, x["ResultMeasure/MeasureUnitCode"]


def stage_salinity(_):
    sal = fetch(WQP_SAL, os.path.join(RAW, "gsl_salinity_2013_2024.csv"))
    chl = fetch(WQP_CHL, os.path.join(RAW, "gsl_chl_2013_2024.csv"))
    by_date = {}
    for d, site, v, unit in surface_rows(sal):
        if unit.lower() != "g/l":
            continue
        by_date.setdefault(d, []).append((site, v))
    chl_by_date = {}
    for d, site, v, unit in surface_rows(chl):
        chl_by_date.setdefault(d, []).append(v)
    out = os.path.join(PUB, "gsl_south_arm_salinity.csv")
    with open(out, "w", newline="") as f:
        w = csv.writer(f)
        w.writerow(["date", "n_samples", "n_sites", "salinity_g_per_l_median", "salinity_wt_pct", "in_natural_range",
                    "chl_a_ug_per_l_surface_median", "n_chl"])
        for d in sorted(by_date):
            vals = [v for _, v in by_date[d]]
            gl = st.median(vals)
            pct = g_per_l_to_wt_pct(gl)
            c = chl_by_date.get(d, [])
            w.writerow([d, len(vals), len({s for s, _ in by_date[d]}), f"{gl:.1f}", f"{pct:.2f}",
                        int(S_LO <= pct <= S_HI), f"{st.median(c):.3g}" if c else "", len(c)])
    n_in = sum(1 for r in csv.DictReader(open(out)) if r["in_natural_range"] == "1")
    # Secchi depth by month (all surface-site visits 2000 onward; USGS stopped recording it in 2016).
    sec = fetch(WQP_SECCHI, os.path.join(RAW, "gsl_secchi_2000_2024.csv"))
    by_month = {}
    for x in csv.DictReader(open(sec, encoding="utf-8")):
        if x["MonitoringLocationIdentifier"] in SITES and x["CharacteristicName"] == "Depth, Secchi disk depth":
            try:
                by_month.setdefault(int(x["ActivityStartDate"][5:7]), []).append(
                    (x["ActivityStartDate"], float(x["ResultMeasureValue"])))
            except ValueError:
                pass
    with open(os.path.join(PUB, "gsl_secchi_monthly.csv"), "w", newline="") as f:
        w = csv.writer(f)
        w.writerow(["month", "n", "secchi_m_median", "secchi_m_p25", "secchi_m_p75", "first_date", "last_date"])
        for m in sorted(by_month):
            v = [y for _, y in by_month[m]]
            ds = sorted(d for d, _ in by_month[m])
            w.writerow([m, len(v), f"{np.median(v):.2f}", f"{np.percentile(v, 25):.2f}", f"{np.percentile(v, 75):.2f}",
                        ds[0], ds[-1]])
    manifest = {
        "id": "gsl_wqp_source",
        "licence": "USGS NWIS via the Water Quality Portal: US public domain",
        "sources": [{"url": WQP_SAL, "local_path": sal.replace(DATA, "$STW_DATA"), "sha256": sha256(sal),
                     "rows": sum(1 for _ in open(sal)) - 1},
                    {"url": WQP_CHL, "local_path": chl.replace(DATA, "$STW_DATA"), "sha256": sha256(chl),
                     "rows": sum(1 for _ in open(chl)) - 1},
                    {"url": WQP_SECCHI, "local_path": sec.replace(DATA, "$STW_DATA"), "sha256": sha256(sec),
                     "rows": sum(1 for _ in open(sec)) - 1}],
        "sites": SITES, "surface_max_depth_m": SURFACE_MAX_DEPTH_M,
        "conversion": "wt% = (g/L) / (10 rho), rho = NaCl solution density at 20 C (CRC Handbook)",
    }
    json.dump(manifest, open(os.path.join(PUB, "gsl_wqp_source.manifest.json"), "w"), indent=1)
    print(f"{len(by_date)} sampling dates, {n_in} in {S_LO}-{S_HI}% -> {out}")


def salinity_table():
    return list(csv.DictReader(open(os.path.join(PUB, "gsl_south_arm_salinity.csv"))))


# ------------------------------------------------------------------ Landsat access

_tok = {"t": 0.0, "v": ""}


def token():
    if time.time() - _tok["t"] > 1500:
        _tok["v"] = requests.get(TOKEN_URL, timeout=60).json()["token"]
        _tok["t"] = time.time()
    return _tok["v"]


def gdal_env():
    os.environ.update(GDAL_DISABLE_READDIR_ON_OPEN="EMPTY_DIR", CPL_VSIL_CURL_ALLOWED_EXTENSIONS=".TIF",
                      GDAL_HTTP_MAX_RETRY="4", GDAL_HTTP_RETRY_DELAY="2")


def point_in_poly(x, y, ring):
    inside = False
    for (x1, y1), (x2, y2) in zip(ring, ring[1:] + ring[:1]):
        if (y1 > y) != (y2 > y) and x < (x2 - x1) * (y - y1) / (y2 - y1) + x1:
            inside = not inside
    return inside


def contains_all(geom):
    rings = [geom["coordinates"][0]] if geom["type"] == "Polygon" else [p[0] for p in geom["coordinates"]]
    for b in POLY.values():
        corners = [(b[0], b[1]), (b[2], b[1]), (b[2], b[3]), (b[0], b[3])]
        if not all(any(point_in_poly(cx, cy, r) for r in rings) for cx, cy in corners):
            return False
    return True


def union_bbox():
    b = np.array(list(POLY.values()))
    return [float(b[:, 0].min()), float(b[:, 1].min()), float(b[:, 2].max()), float(b[:, 3].max())]


def stage_scenes(_):
    sal = [r for r in salinity_table() if r["in_natural_range"] == "1"]
    sal_dates = [date.fromisoformat(r["date"]) for r in sal]
    items, seen = [], set()
    for year in range(2013, 2025):
        body = {"collections": ["landsat-c2-l2"], "bbox": union_bbox(), "limit": 500,
                "datetime": f"{year}-01-01T00:00:00Z/{year}-12-31T23:59:59Z",
                "query": {"platform": {"in": ["landsat-8", "landsat-9"]}}}
        r = requests.post(STAC, json=body, timeout=120).json()
        for f in r["features"]:
            p = f["properties"]
            if not contains_all(f["geometry"]):
                continue
            d = date.fromisoformat(p["datetime"][:10])
            key = (d.isoformat(), p["landsat:wrs_path"])
            if key in seen:
                continue
            best = min(sal_dates, key=lambda s: abs((s - d).days), default=None)
            if best is None or abs((best - d).days) > MATCH_DAYS:
                continue
            seen.add(key)
            items.append({"id": f["id"], "date": d.isoformat(), "platform": p["platform"],
                          "path": p["landsat:wrs_path"], "row": p["landsat:wrs_row"],
                          "sun_elevation": p.get("view:sun_elevation"), "sun_azimuth": p.get("view:sun_azimuth"),
                          "scene_cloud": p.get("eo:cloud_cover"), "salinity_date": best.isoformat(),
                          "salinity_offset_days": (d - best).days,
                          "assets": {k: f["assets"][k]["href"] for k in list(BANDS) + ["qa_pixel", "qa_aerosol"]}})
    items.sort(key=lambda x: x["date"])
    os.makedirs(REFS, exist_ok=True)
    json.dump(items, open(os.path.join(REFS, "gsl_candidates.json"), "w"), indent=0)
    print(f"{len(items)} candidate scenes within {MATCH_DAYS} days of an in-range salinity date")


def read_window(href, bbox_utm, crs_epsg=32612):
    import rasterio
    from rasterio.windows import from_bounds
    with rasterio.open(href + "?" + token()) as ds:
        if ds.crs.to_epsg() != crs_epsg:
            raise RuntimeError(f"unexpected CRS {ds.crs}")
        w = from_bounds(*bbox_utm, ds.transform).round_offsets().round_lengths()
        return ds.read(1, window=w), ds.window_transform(w)


def box_masks(transform, shape):
    from pyproj import Transformer
    from rasterio.features import geometry_mask
    t = Transformer.from_crs(4326, 32612, always_xy=True)
    out = {}
    for name, b in POLY.items():
        ring = [t.transform(x, y) for x, y in [(b[0], b[1]), (b[2], b[1]), (b[2], b[3]), (b[0], b[3]), (b[0], b[1])]]
        out[name] = geometry_mask([{"type": "Polygon", "coordinates": [ring]}], out_shape=shape,
                                  transform=transform, invert=True)
    return out


def utm_bbox(pad_m=0.0):
    from pyproj import Transformer
    t = Transformer.from_crs(4326, 32612, always_xy=True)
    b = union_bbox()
    xs, ys = zip(*[t.transform(x, y) for x in (b[0], b[2]) for y in (b[1], b[3])])
    return (min(xs) - pad_m, min(ys) - pad_m, max(xs) + pad_m, max(ys) + pad_m)


def clear_water(qa):
    bad = (qa & 0b111111) != 0                  # fill, dilated cloud, cirrus, cloud, shadow, snow
    cloud_conf = (qa >> 8) & 3
    cirrus_conf = (qa >> 14) & 3
    return ((qa >> 7) & 1).astype(bool) & ~bad & (cloud_conf <= 1) & (cirrus_conf <= 1)


def process(item):
    bbox = utm_bbox(300.0)
    qa, tr = read_window(item["assets"]["qa_pixel"], bbox)
    masks = box_masks(tr, qa.shape)
    cw = clear_water(qa)
    rec = {k: item[k] for k in ("id", "date", "platform", "path", "row", "sun_elevation", "sun_azimuth",
                                "scene_cloud", "salinity_date", "salinity_offset_days")}
    rec["boxes"] = {}
    frac = {n: float(cw[m].mean()) for n, m in masks.items()}
    if max(frac.values()) < CLEAR_MIN:
        rec["boxes"] = {n: {"clear_frac": f} for n, f in frac.items()}
        return rec
    bands = {}
    for k, b in BANDS.items():
        dn, tr2 = read_window(item["assets"][k], bbox)
        assert dn.shape == qa.shape and tuple(tr2)[:6] == tuple(tr)[:6]
        bands[b] = np.where((dn > 0) & (dn <= 65455), dn * 2.75e-5 - 0.2, np.nan)
    aer, _ = read_window(item["assets"]["qa_aerosol"], bbox)
    for n, m in masks.items():
        e = {"clear_frac": frac[n]}
        if frac[n] >= CLEAR_MIN:
            sel = m & cw
            e["n"] = int(sel.sum())
            e["high_aerosol_frac"] = float((((aer[sel] >> 6) & 3) == 3).mean())
            for b, rho in bands.items():
                v = rho[sel] / math.pi
                v = v[np.isfinite(v)]
                e[f"rrs_{b}"] = [float(np.percentile(v, q)) for q in (25, 50, 75)]
            for b in ("B2", "B3", "B4"):
                v = (bands[b][sel] - bands["B7"][sel]) / math.pi
                e[f"rrs_{b}_swir_offset_median"] = float(np.nanmedian(v))
        rec["boxes"][n] = e
    return rec


def stage_extract(args):
    gdal_env()
    items = json.load(open(os.path.join(REFS, "gsl_candidates.json")))
    out = os.path.join(REFS, "gsl_scene_stats.jsonl")
    done = set()
    if os.path.exists(out):
        done = {json.loads(l)["id"] for l in open(out) if l.strip()}
    todo = [i for i in items if i["id"] not in done]
    if args.limit:
        todo = todo[: args.limit]
    print(f"{len(items)} candidates, {len(done)} done, {len(todo)} to do")

    def safe(it):
        for attempt in range(3):
            try:
                return process(it)
            except Exception as e:  # network errors: retry, then record nothing (rerun picks it up)
                err = repr(e)
                time.sleep(5)
        print("FAILED", it["id"], err, file=sys.stderr)
        return None

    with ThreadPoolExecutor(args.workers) as ex, open(out, "a") as f:
        for k, rec in enumerate(ex.map(safe, todo)):
            if rec is None:
                continue
            f.write(json.dumps(rec) + "\n")
            f.flush()
            if k % 10 == 0:
                print(k, rec["id"], {n: round(b["clear_frac"], 3) for n, b in rec["boxes"].items()}, flush=True)


def stage_check_polygons(_):
    """All boxes must be water and >= 3 km from non-water in the lowest-level scene."""
    from scipy.ndimage import distance_transform_edt
    gdal_env()
    cands = json.load(open(os.path.join(REFS, "gsl_candidates.json"))) if os.path.exists(
        os.path.join(REFS, "gsl_candidates.json")) else []
    body = {"collections": ["landsat-c2-l2"], "ids": ["LC08_L2SP_038032_20220704_02_T1"]}
    f = requests.post(STAC, json=body, timeout=60).json()["features"][0]
    qa, tr = read_window(f["assets"]["qa_pixel"]["href"], utm_bbox(6000.0))
    water = ((qa >> 7) & 1).astype(bool)
    # Non-water includes clouds over land; the 2022-07-04 scene is 0.4% cloud.
    dist_m = distance_transform_edt(water) * 30.0
    masks = box_masks(tr, qa.shape)
    res = {}
    for n, m in masks.items():
        res[n] = {"water_frac": float(water[m].mean()), "min_dist_to_nonwater_km": float(dist_m[m].min() / 1000.0)}
    ok = all(v["water_frac"] == 1.0 and v["min_dist_to_nonwater_km"] >= 3.0 for v in res.values())
    print(json.dumps(res, indent=1), "PASS" if ok else "FAIL")
    json.dump({"scene": f["id"], "result": res, "pass": ok}, open(os.path.join(PUB, "gsl_polygon_check.json"), "w"),
              indent=1)


def pct(v, q):
    return float(np.percentile(v, q))


def stage_table(_):
    recs = [json.loads(l) for l in open(os.path.join(REFS, "gsl_scene_stats.jsonl")) if l.strip()]
    sal = {r["date"]: r for r in salinity_table()}
    rows = []
    for r in recs:
        for n, b in r["boxes"].items():
            if "n" not in b:
                continue
            s = sal[r["salinity_date"]]
            rows.append({"scene": r["id"], "date": r["date"], "box": n, "sun_zenith_deg": round(90 - r["sun_elevation"], 2),
                         "salinity_date": r["salinity_date"], "salinity_offset_days": r["salinity_offset_days"],
                         "salinity_wt_pct": s["salinity_wt_pct"], "chl_surface_ug_per_l": s["chl_a_ug_per_l_surface_median"],
                         "n_pixels": b["n"], "clear_frac": round(b["clear_frac"], 4),
                         "high_aerosol_frac": round(b["high_aerosol_frac"], 3),
                         **{f"rrs_{b2}_{q}": f"{b[f'rrs_{b2}'][i]:.5f}" for b2 in ("B2", "B3", "B4", "B5", "B7")
                            for i, q in enumerate(("p25", "p50", "p75"))},
                         **{f"rrs_{b2}_swir_offset": f"{b[f'rrs_{b2}_swir_offset_median']:.5f}" for b2 in ("B2", "B3", "B4")}})
    rows.sort(key=lambda x: (x["date"], x["box"]))
    with open(os.path.join(PUB, "gsl_rrs_scene_box.csv"), "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(rows[0]))
        w.writeheader()
        w.writerows(rows)
    # One value per scene (median over its clear boxes), then pooled over scenes.
    scenes = {}
    for x in rows:
        scenes.setdefault(x["scene"], []).append(x)
    per_scene = []
    for sid, xs in scenes.items():
        e = {"scene": sid, "date": xs[0]["date"], "month": int(xs[0]["date"][5:7]), "year": int(xs[0]["date"][:4]),
             "sun_zenith_deg": xs[0]["sun_zenith_deg"], "salinity_wt_pct": float(xs[0]["salinity_wt_pct"]),
             "chl_surface_ug_per_l": xs[0]["chl_surface_ug_per_l"], "boxes": len(xs)}
        for b in ("B2", "B3", "B4", "B5", "B7"):
            e[f"rrs_{b}"] = float(np.median([float(x[f"rrs_{b}_p50"]) for x in xs]))
        for b in ("B2", "B3", "B4"):
            e[f"rrs_{b}_swir_offset"] = float(np.median([float(x[f"rrs_{b}_swir_offset"]) for x in xs]))
        per_scene.append(e)
    per_scene.sort(key=lambda e: e["date"])
    # QC (fixed rule): LaSRC aerosol over-correction shows up as negative visible or
    # strongly negative NIR Rrs over water; such scenes are listed but not pooled.
    rejected = [e for e in per_scene if min(e["rrs_B2"], e["rrs_B3"], e["rrs_B4"]) <= 0.0 or e["rrs_B5"] < QC_NIR_MIN]
    per_scene = [e for e in per_scene if e not in rejected]

    def pool(sel):
        if not sel:
            return None
        o = {"n_scenes": len(sel), "dates": [e["date"] for e in sel],
             "sun_zenith_deg_median": float(np.median([e["sun_zenith_deg"] for e in sel]))}
        for b in ("B2", "B3", "B4", "B5", "B7"):
            v = [e[f"rrs_{b}"] for e in sel]
            o[f"rrs_{b}"] = {"median": pct(v, 50), "p25": pct(v, 25), "p75": pct(v, 75)}
        for b in ("B2", "B3", "B4"):
            v = [e[f"rrs_{b}_swir_offset"] for e in sel]
            o[f"rrs_{b}_swir_offset_median"] = pct(v, 50)
        return o

    groups = {"all": per_scene,
              "june": [e for e in per_scene if e["month"] == 6],
              "may_to_july": [e for e in per_scene if 5 <= e["month"] <= 7],
              "grazing_season_jun_sep": [e for e in per_scene if 6 <= e["month"] <= 9],
              "odd_years": [e for e in per_scene if e["year"] % 2 == 1],
              "even_years": [e for e in per_scene if e["year"] % 2 == 0]}
    for m in range(1, 13):
        groups[f"month_{m:02d}"] = [e for e in per_scene if e["month"] == m]
    ref = {
        "id": "gsl_rrs_reference", "task": "water-lakes-0004", "metric": "lakes.colour_err",
        "generator": "layers/water-lakes/tools/gsl_ref.py",
        "definition": "Rrs (1/sr) = Landsat 8/9 C2 L2 SR / pi, median over clear-water pixels in each fixed box "
                      "(gsl_open_water_polygons.json), median over boxes per scene, then median and IQR over scenes. "
                      "Scenes: within 10 days of a USGS surface salinity date in 13 to 17 wt% (gsl_south_arm_salinity.csv), "
                      ">= 95% clear water in a box.",
        "caveats": ["LaSRC (land algorithm) over water: no glint or sky-reflection removal, land aerosol model; "
                    "land-type corrections are biased over water (Pahlevan et al. 2017, RSE 190); size here UNVERIFIED. "
                    "rrs_*_swir_offset_median subtracts band 7 as a crude bound.",
                    "Today's south arm at 13 to 17 wt% stands in for the natural lake; it is shallower (lake level "
                    "4,190 to 4,196 ft vs 4,207 ft) and cut off from the north arm by the causeway.",
                    "Bottom reflectance assumed negligible: boxes lie over the deep basin (deep brine layer below about 6.5 m)."],
        "oli_bands": {"B2": "452-512 nm", "B3": "533-590 nm", "B4": "636-673 nm"},
        "licence": "derived from Landsat Collection 2 and USGS NWIS data, US public domain",
        "qc": f"scene rejected if any visible band Rrs <= 0 or Rrs(B5) < {QC_NIR_MIN} /sr (LaSRC over-correction)",
        "groups": {k: pool(v) for k, v in groups.items()},
        "per_scene": per_scene,
        "rejected_scenes": [{"scene": e["scene"], "date": e["date"],
                             **{b: round(e[f"rrs_{b}"], 5) for b in ("B2", "B3", "B4", "B5")}} for e in rejected],
    }
    json.dump(ref, open(os.path.join(PUB, "gsl_rrs_reference.json"), "w"), indent=1)
    print(f"{len(rows)} scene-box rows, {len(per_scene)} scenes; june {len(groups['june'])}")
    for k in ("all", "june", "grazing_season_jun_sep"):
        g = ref["groups"][k]
        if g:
            print(k, g["n_scenes"], {b: round(g[f"rrs_{b}"]["median"], 5) for b in ("B2", "B3", "B4")})


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("stage", choices=["salinity", "check-polygons", "scenes", "extract", "table", "all"])
    ap.add_argument("--workers", type=int, default=6)
    ap.add_argument("--limit", type=int, default=0)
    a = ap.parse_args()
    stages = {"salinity": stage_salinity, "check-polygons": stage_check_polygons, "scenes": stage_scenes,
              "extract": stage_extract, "table": stage_table}
    for s in (list(stages) if a.stage == "all" else [a.stage]):
        stages[s](a)


if __name__ == "__main__":
    main()
