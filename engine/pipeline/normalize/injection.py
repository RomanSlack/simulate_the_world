"""Known-offset injection suite and geodetic control check for the Normalize stage
(task data-pipeline-0003; method from spike S4: datum code is validated by injecting known
errors and by geodetic control, never by agreement with another DEM).

    python -I pipeline/run.py normalize.injection [--full]

For each source type a synthetic world-frame terrain T(lat, lon) is rendered into a source the
way a producer would, through an INDEPENDENT forward model:
- Copernicus (WGS84(G1150), EGM2008): H = T - N, N from GeographicLib's GeoidEval (its own
  cubic, not our Catmull-Rom port);
- 3DEP (NAD83(2011) UTM 12N, NAVD88 via GEOID12B or GEOID18): the published 14-parameter
  "ITRF2020 to NAD83(2011)" Helmert typed in as an explicit PROJ pipeline (not PROJ's
  operation search, which S4 caught returning null transforms), and the geoid read straight
  from NGS's own binary grid (GEOID12B) with our bilinear, or PROJ's GEOID18 GeoTIFF.
Then the source, possibly with one injected mistake, goes through pipeline.normalize with
its catalog datum record, and the displacement (dE, dN) and vertical offset dz of the output
against T are recovered by Gauss-Newton on all posts. The metric is the largest
|recovered - injected| over every case (`pipeline/datum_injection_err_m`, target <= 0.01 m).

Mistakes (S4's single-mistake table plus random shifts):
- geoid not applied by the producer (heights ellipsoidal, record says orthometric): dz = mean N
- NAD83(2011) treated as WGS84/ITRF (no Helmert): d, dz = the Helmert displacement at the site
- wrong US geoid (GEOID12B data declared GEOID18): dz = mean(N18 - N12B)
- pixel registration misread (area vs point): half a post
- random shifts: dE, dN, dz with magnitudes uniform in 0.1 to 5 m (fixed seed)
"""
import json
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import numpy as np
import pyproj
import rasterio
from rasterio.transform import from_origin

from .. import RAW, STW, catalog
from . import DatumError, from_world, geoid_n, to_world

LAT0, LON0 = 40.60, -111.80
KY, KX = 110_960.0, 111_320.0 * np.cos(np.radians(LAT0))   # m per degree, local
GEOIDEVAL = STW / "tools/geographiclib-2.5/bin/GeoidEval"
HELMERT_ITRF2020_TO_NAD83_2011 = (
    # EPSG "ITRF2020 to NAD83(2011) (1)" (NGS, 2022), coordinate frame convention, t0 = 2010.0
    "+proj=helmert +x=1.0039 +y=-1.90961 +z=-0.54117 +rx=0.02678138 +ry=-0.00042027 "
    "+rz=0.01093206 +s=-5.109e-05 +dx=0.00079 +dy=-0.0007 +dz=-0.00124 +drx=6.667e-05 "
    "+dry=-0.00075744 +drz=-5.133e-05 +ds=-7.201e-05 +t_epoch=2010 +convention=coordinate_frame")
_ITRF_TO_NAD = pyproj.Transformer.from_pipeline(
    "+proj=pipeline +step +proj=unitconvert +xy_in=deg +xy_out=rad +step +proj=cart +ellps=GRS80 "
    f"+step {HELMERT_ITRF2020_TO_NAD83_2011} +step +inv +proj=cart +ellps=GRS80 "
    "+step +proj=unitconvert +xy_in=rad +xy_out=deg")
_UTM = pyproj.Transformer.from_pipeline("+proj=utm +zone=12 +ellps=GRS80")  # fwd: lon/lat deg -> E, N


def T(lat, lon):
    """Synthetic terrain (m above the ellipsoid, world frame): long waves so that bilinear
    interpolation error between 1 to 30 m posts stays at the millimetre level."""
    x = (lon - LON0) * KX
    y = (lat - LAT0) * KY
    return (1600.0 + 400.0 * np.sin(2 * np.pi * x / 31_000.0) * np.cos(2 * np.pi * y / 27_000.0)
            + 0.06 * x - 0.03 * y)


def field_err(lat, lon, h, dz_field):
    """Pointwise check for injected vertical error fields (geoid omitted, wrong geoid): the
    recovered offset at each post is h - T(p); returns max |recovered - injected| and the mean
    recovered offset."""
    r = h - T(lat, lon)
    return float(np.max(np.abs(r - dz_field))), float(np.mean(r))


def utm_shift_local(E, N, dE, dN):
    """A shift given in UTM grid metres as true east/north metres (grid convergence is about
    0.5 degrees here and the scale factor 0.9996, so a 5 m grid shift is 4.5 cm off in local
    axes if this is ignored)."""
    lo0, la0 = _UTM.transform(E, N, direction="INVERSE")
    lo1, la1 = _UTM.transform(E + dE, N + dN, direction="INVERSE")
    return float(np.mean((lo1 - lo0) * KX)), float(np.mean((la1 - la0) * KY))


def recover(lat, lon, h):
    """Gauss-Newton for (dE, dN, dz): h = T(p - d) + dz, d in local metres."""
    p = np.zeros(3)
    for _ in range(8):
        la = lat - p[1] / KY
        lo = lon - p[0] / KX
        f0 = T(la, lo)
        e = 0.5
        gx = (T(la, lo + e / KX) - T(la, lo - e / KX)) / (2 * e)
        gy = (T(la + e / KY, lo) - T(la - e / KY, lo)) / (2 * e)
        r = h - (f0 + p[2])
        J = np.stack([-gx, -gy, np.ones_like(gx)], axis=1)
        dp, *_ = np.linalg.lstsq(J, r, rcond=None)
        p += dp
        if np.max(np.abs(dp)) < 1e-6:
            break
    return p


# ---- independent producer-side models ---------------------------------------------
def geoideval(lat, lon):
    inp = "\n".join(f"{a:.10f} {b:.10f}" for a, b in zip(np.ravel(lat), np.ravel(lon)))
    out = subprocess.run([str(GEOIDEVAL), "-d", str(RAW / "egm2008/geoids"), "-n", "egm2008-2_5"],
                         input=inp, capture_output=True, text=True, check=True).stdout
    return np.array([float(v) for v in out.split()]).reshape(np.shape(lat))


class NgsBin:
    """NGS geoid .bin (big-endian 'unix' format), bilinear, read without PROJ."""

    def __init__(self, path):
        b = Path(path).read_bytes()
        self.lat0, self.lon0, self.dla, self.dlo = struct.unpack(">4d", b[:32])
        self.nla, self.nlo, _ = struct.unpack(">3i", b[32:44])
        self.a = np.frombuffer(b[44:44 + 4 * self.nla * self.nlo], dtype=">f4").reshape(self.nla, self.nlo).astype(np.float64)

    def n(self, lat, lon):
        fy = (lat - self.lat0) / self.dla
        fx = (np.mod(lon, 360.0) - self.lon0) / self.dlo
        y0, x0 = np.floor(fy).astype(int), np.floor(fx).astype(int)
        ty, tx = fy - y0, fx - x0
        a = self.a
        return ((a[y0, x0] * (1 - tx) + a[y0, x0 + 1] * tx) * (1 - ty)
                + (a[y0 + 1, x0] * (1 - tx) + a[y0 + 1, x0 + 1] * tx) * ty)


def produce_3dep(E, N, geoid_fn, skip_helmert=False):
    """Producer: UTM posts (E, N) -> NAVD88 heights of T, iterating on the world height."""
    lon_n, lat_n = _UTM.transform(E, N, direction="INVERSE")
    t = np.full_like(E, 2020.0)
    h = np.full_like(E, 1600.0)
    for _ in range(3):
        if skip_helmert:
            lat_w, lon_w, h_nad = lat_n, lon_n, None
        else:
            lon_w, lat_w, _, _ = _ITRF_TO_NAD.transform(lon_n, lat_n, h, t, direction="INVERSE")
        h = T(lat_w, lon_w)
    if skip_helmert:
        h_nad = h
    else:
        lon_w, lat_w, _, _ = _ITRF_TO_NAD.transform(lon_n, lat_n, np.zeros_like(E), t, direction="INVERSE")
        h_w = T(lat_w, lon_w)
        _, _, h_nad, _ = _ITRF_TO_NAD.transform(lon_w, lat_w, h_w, t)
    return h_nad - geoid_fn(lat_n, lon_n)


def helmert_displacement(E, N):
    """Where NAD83(2011) coordinates land in ITRF2020@2020.0 (dE, dN in local metres, dU)."""
    lon_n, lat_n = _UTM.transform(E, N, direction="INVERSE")
    t = np.full_like(E, 2020.0)
    lon_w, lat_w, h_w, _ = _ITRF_TO_NAD.transform(lon_n, lat_n, np.full_like(E, 1600.0), t, direction="INVERSE")
    return np.array([np.mean((lon_w - lon_n) * KX), np.mean((lat_w - lat_n) * KY), np.mean(h_w - 1600.0)])


def _write_tif(path, a, x0, y0, dx, dy, crs, area_or_point):
    with rasterio.open(path, "w", driver="GTiff", width=a.shape[1], height=a.shape[0], count=1,
                       dtype="float64", crs=crs, transform=from_origin(x0, y0, dx, dy)) as d:
        d.write(a, 1)
        d.update_tags(AREA_OR_POINT=area_or_point)


def run(quick=True, seed=7):
    t0 = time.time()
    rng = np.random.default_rng(seed)
    cases = []

    def case(src, name, inj, rec, err=None):
        if err is None:
            err = float(np.max(np.abs(np.asarray(rec) - np.asarray(inj))))
        cases.append({"source": src, "case": name, "injected": [round(float(v), 4) for v in inj],
                      "recovered": [round(float(v), 4) for v in rec], "err_m": err})

    n = 40 if quick else 120
    # ---------------- Copernicus EGM2008 -------------------------------------------
    cop = catalog.load("copernicus-glo30-utah").datum
    lat = LAT0 - 0.1 + np.arange(n) * (0.2 / n)
    lon = LON0 - 0.1 + np.arange(n) * (0.2 / n)
    LA, LO = [a.ravel() for a in np.meshgrid(lat, lon, indexing="ij")]
    Nge = geoideval(LA, LO)
    H = T(LA, LO) - Nge
    la, lo, h = to_world(cop, LO, LA, H)
    case("copernicus", "correct record", [0, 0, 0], recover(la, lo, h))
    la, lo, h = to_world(cop, LO, LA, H + Nge)                      # producer forgot the geoid
    err, mean = field_err(la, lo, h, Nge)
    case("copernicus", "geoid not applied (one side orthometric), pointwise", [0, 0, Nge.mean()], [0, 0, mean], err)
    for k in range(3 if quick else 10):
        d = rng.uniform(0.1, 5.0, 3) * rng.choice([-1, 1], 3)
        # producer's posts carry T at p but are labelled at p + d (and +dz)
        H2 = T(LA, LO) - Nge + d[2]
        la, lo, h = to_world(cop, LO + d[0] / KX, LA + d[1] / KY, H2)
        case("copernicus", f"random shift {k}", d, recover(la, lo, h))
    # pixel registration through a real GeoTIFF: posts every 1", file says Point
    with tempfile.TemporaryDirectory(dir=str(STW)) as td:
        sp = 1.0 / 3600
        m = 720 if quick else 1440   # 0.2 or 0.4 degrees: shift and offset must be separable
        plat = LAT0 + 0.05 - np.arange(m) * sp
        plon = LON0 - 0.05 + np.arange(m) * sp
        PLA, PLO = np.meshgrid(plat, plon, indexing="ij")
        grid_n = geoideval(PLA, PLO)
        a = T(PLA, PLO) - grid_n
        p = Path(td) / "cop.tif"
        # GDAL convention for a Point file: origin half a post up-left of the first post
        _write_tif(p, a, plon[0] - sp / 2, plat[0] + sp / 2, sp, sp, "EPSG:4326", "Point")
        from ..tile.sources import ProjectedRaster
        qa, qo = [v.ravel() for v in np.meshgrid(plat[10:-10:9] - sp / 3, plon[10:-10:9] + sp / 4, indexing="ij")]
        ok = ProjectedRaster(p, cop).heights(qa, qo)
        case("copernicus", "pixel-is-point read correctly (GeoTIFF)", [0, 0, 0], recover(qa, qo, ok))
        bad = dict(cop, pixel_registration="area")
        hb = ProjectedRaster(p, bad).heights(qa, qo)
        case("copernicus", "read as pixel-is-area (half-post shift)", [sp / 2 * KX, -sp / 2 * KY, 0], recover(qa, qo, hb))

    # ---------------- 3DEP NAD83(2011) / NAVD88 ------------------------------------
    g12 = NgsBin(RAW / "ngs_geoid/g2012bu0.bin")
    E0, N0 = _UTM.transform(LON0, LAT0)
    e = E0 - 4000 + np.arange(n) * (8000 / n)
    nn = N0 - 4000 + np.arange(n) * (8000 / n)
    EE, NN = [v.ravel() for v in np.meshgrid(e, nn, indexing="ij")]
    hel = helmert_displacement(EE, NN)
    for gname, gfn, item in (("GEOID12B", g12.n, "usgs-3dep-1m-ut-statewide-ncentral-2020"),
                             ("GEOID18", lambda a, b: geoid_n("GEOID18", a, b), "usgs-3dep-1m-ut-2023-saltlakeco")):
        rec = catalog.load(item).datum
        src = f"3dep-{gname}"
        H = produce_3dep(EE, NN, gfn)
        la, lo, h = to_world(rec, EE, NN, H)
        case(src, "correct record", [0, 0, 0], recover(la, lo, h))
        lon_n, lat_n = _UTM.transform(EE, NN, direction="INVERSE")
        Ng = gfn(lat_n, lon_n)
        la, lo, h = to_world(rec, EE, NN, H + Ng)
        err, mean = field_err(la, lo, h, Ng)
        case(src, "geoid not applied (one side orthometric), pointwise", [0, 0, Ng.mean()], [0, 0, mean], err)
        Hw = produce_3dep(EE, NN, gfn, skip_helmert=True)
        la, lo, h = to_world(rec, EE, NN, Hw)
        case(src, "NAD83(2011) treated as WGS84 (no Helmert)", hel, recover(la, lo, h))
        other = "GEOID18" if gname == "GEOID12B" else "GEOID12B"
        la, lo, h = to_world(dict(rec, geoid_model=other), EE, NN, H)
        dN = geoid_n(other, lat_n, lon_n) - Ng
        err, mean = field_err(la, lo, h, dN)
        case(src, f"wrong geoid ({gname} data declared {other}), pointwise", [0, 0, dN.mean()], [0, 0, mean], err)
        for k in range(3 if quick else 10):
            d = rng.uniform(0.1, 5.0, 3) * rng.choice([-1, 1], 3)
            la, lo, h = to_world(rec, EE + d[0], NN + d[1], H + d[2])
            dl = utm_shift_local(EE, NN, d[0], d[1])
            case(src, f"random shift {k} (UTM grid {d[0]:+.2f}, {d[1]:+.2f})", [dl[0], dl[1], d[2]], recover(la, lo, h))
    # pixel registration on a 1 m UTM raster (file says Area, record misread as point)
    with tempfile.TemporaryDirectory(dir=str(STW)) as td:
        rec = catalog.load("usgs-3dep-1m-ut-2023-saltlakeco").datum
        m, sp = 800, 10.0   # 10 m posts over 8 km: the registration logic is spacing-independent
        ce = E0 - 4000 + sp / 2 + sp * np.arange(m)
        cn = N0 + 4000 - sp / 2 - sp * np.arange(m)
        CE, CN = np.meshgrid(ce, cn)
        a = produce_3dep(CE.ravel(), CN.ravel(), lambda x, y: geoid_n("GEOID18", x, y)).reshape(m, m)
        p = Path(td) / "lidar.tif"
        _write_tif(p, a, E0 - 4000, N0 + 4000, sp, sp, "EPSG:26912", "Area")
        from ..tile.sources import ProjectedRaster
        qe, qn = [v.ravel() for v in np.meshgrid(ce[20:-20:7] + 3.0, cn[20:-20:7] - 2.0)]
        lo_n, la_n = _UTM.transform(qe, qn, direction="INVERSE")
        lo_w, la_w, _, _ = _ITRF_TO_NAD.transform(lo_n, la_n, np.full_like(qe, 1600.0), np.full_like(qe, 2020.0), direction="INVERSE")
        hgood = ProjectedRaster(p, rec).heights(la_w, lo_w)
        case("3dep-GEOID18", "pixel-is-area read correctly (GeoTIFF)", [0, 0, 0], recover(la_w, lo_w, hgood))
        hbad = ProjectedRaster(p, dict(rec, pixel_registration="point")).heights(la_w, lo_w)
        hp = utm_shift_local(qe, qn, -sp / 2, sp / 2)
        case("3dep-GEOID18", "read as pixel-is-point (half-post shift)", [hp[0], hp[1], 0], recover(la_w, lo_w, hbad))

    # ---------------- fail closed --------------------------------------------------
    fails = {}
    for name, fn in (
            ("unknown horizontal frame", lambda: to_world(dict(cop, horizontal_frame="WGS84"), [0.0], [0.0], [0.0])),
            ("unknown geoid model", lambda: to_world(dict(rec, geoid_model="GEOID99"), [E0], [N0], [0.0])),
            ("missing datum field", lambda: to_world({k: v for k, v in rec.items() if k != "geoid_model"}, [E0], [N0], [0.0])),
            ("point outside the geoid grid", lambda: geoid_n("GEOID18", np.array([48.0]), np.array([2.0]))),
            ("missing grid file", _missing_grid)):
        try:
            fn()
            fails[name] = "NOT RAISED"
        except (DatumError, KeyError, ValueError) as ex:
            fails[name] = f"raised {type(ex).__name__}"
    worst = max(c["err_m"] for c in cases)
    return {"pipeline/datum_injection_err_m": worst, "cases": cases, "fail_closed": fails,
            "helmert_nad83_to_itrf2020_at_2020": [round(float(v), 4) for v in hel],
            "seconds": round(time.time() - t0, 1), "quick": quick}


def _missing_grid():
    from . import GEOID_GRIDS, _cache
    saved = dict(GEOID_GRIDS)
    try:
        GEOID_GRIDS["GEOID18"] = "us_noaa_g2018u0_absent.tif"
        _cache.pop(("geoid", "GEOID18"), None)
        geoid_n("GEOID18", np.array([40.6]), np.array([-111.8]))
    finally:
        GEOID_GRIDS.clear()
        GEOID_GRIDS.update(saved)
        _cache.pop(("geoid", "GEOID18"), None)


def control_marks():
    """NGS marks around the Salt Lake Valley with NAD83(2011) ellipsoid heights and adjusted
    NAVD88 heights: (1) H + N_GEOID18 vs published NAD83(2011) h; (2) the full normalize chain
    (record NAD83(2011) geographic + NAVD88/GEOID18) vs the published h pushed through the
    independent Helmert to ITRF2020@2020.0."""
    d = json.loads((RAW / "ngs_marks/radial_slv_30mi.json").read_text())
    ms = [m for m in d if m["posDatum"].strip() == "NAD 83(2011)" and m["ellipHeight"].strip()
          and m["orthoHt"].strip() and m["vertSource"].strip() == "ADJUSTED" and m["vertDatum"].strip() == "NAVD 88"]
    lat = np.array([float(m["lat"]) for m in ms])
    lon = np.array([float(m["lon"]) for m in ms])
    h = np.array([float(m["ellipHeight"]) for m in ms])
    H = np.array([float(m["orthoHt"]) for m in ms])
    N = geoid_n("GEOID18", lat, lon)
    rec = dict(catalog.load("usgs-3dep-1m-ut-2023-saltlakeco").datum, horizontal_crs="EPSG:6318")
    la_w, lo_w, h_w = to_world(rec, lon, lat, H)
    t = np.full_like(lat, 2020.0)
    lo_r, la_r, h_r, _ = _ITRF_TO_NAD.transform(lon, lat, h, t, direction="INVERSE")
    rows = []
    for k, m in enumerate(ms):
        rows.append({"pid": m["pid"], "name": m["name"].strip(), "county": m["stCounty"].strip(),
                     "lat": lat[k], "lon": lon[k], "nad83_h": h[k], "navd88_H": H[k], "N_geoid18": round(float(N[k]), 4),
                     "N_published": float(m["geoidHt"]),
                     "chain_geoid_err_m": round(float(N[k] - float(m["geoidHt"])), 4),
                     "geoid_resid_m": round(float(H[k] + N[k] - h[k]), 4),
                     "world_resid_m": round(float(h_w[k] - h_r[k]), 4),
                     "world_horiz_resid_m": round(float(np.hypot((lo_w[k] - lo_r[k]) * KX, (la_w[k] - la_r[k]) * KY)), 5)})
    return {"marks": rows, "n": len(rows),
            # our chain vs NGS's own GEOID18 value at each mark (the transform under test)
            "max_abs_chain_geoid_err_m": max(abs(r["chain_geoid_err_m"]) for r in rows),
            "max_abs_world_horiz_resid_m": max(r["world_horiz_resid_m"] for r in rows),
            # published H + N vs published h: includes each mark's own misfit to GEOID18
            "marks_within_2cm": sum(abs(r["geoid_resid_m"]) <= 0.02 for r in rows),
            "max_abs_geoid_resid_m": max(abs(r["geoid_resid_m"]) for r in rows),
            "max_abs_world_resid_m": max(abs(r["world_resid_m"]) for r in rows),
            "source": "https://geodesy.noaa.gov/api/nde/radial?lat=40.65&lon=-111.9&radius=30 (fetched 2026-12-10)"}


if __name__ == "__main__":
    res = run(quick="--full" not in sys.argv)
    res["control"] = control_marks()
    for c in res["cases"]:
        print(f"{c['source']:14s} {c['case']:48s} inj {c['injected']} rec {c['recovered']} err {c['err_m']:.4f}")
    print(json.dumps(res["fail_closed"], indent=1))
    for r in res["control"]["marks"]:
        print(r)
    c = res["control"]
    print(f"pipeline/datum_injection_err_m = {res['pipeline/datum_injection_err_m']:.5f} m; control ({c['n']} marks): "
          f"chain N vs NGS N max {c['max_abs_chain_geoid_err_m']:.4f} m, horizontal vs independent Helmert "
          f"{c['max_abs_world_horiz_resid_m']:.5f} m, H + N - h within 2 cm at {c['marks_within_2cm']}/{c['n']} "
          f"(worst {c['max_abs_geoid_resid_m']:.3f} m); {res['seconds']} s")
    out = STW / "builds/normalize_injection.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(res, indent=1, default=float))
