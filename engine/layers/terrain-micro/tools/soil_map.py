#!/usr/bin/env python3
"""Soil survey to near-ground parameters: $STW_DATA/derived/soils/aoi-v1.bin (ADR 0128).

Inputs (all public domain, NRCS):
  derived/ecology/aoi/mukey.tif       gNATSGO map unit key, 30 m, CONUS Albers
  raw/ecology/sda/components_*.json   map unit components (Soil Data Access)
  raw/soils/{horizons,frags,surffrags,parent}.jsonl   surface horizon data (tools/soil_sda.py)
  raw/soils/colours.jsonl             official series colours (tools/osd_colours.py)

Per map unit the area-weighted mean over its natural components (series with a surface horizon;
"Urban land", pits and dumps fall away). Units without any take the nearest mapped soil.
File: magic 'STWSOIL1', u32 width, height, units, params; f64 origin x, y, cell (Albers m);
units x params f32; width x height u16 (row 0 north).
"""
import glob, json, os, pathlib, struct
import numpy as np
import rasterio
from scipy import ndimage

D = pathlib.Path(os.environ.get("STW_DATA", "/data/stw"))
F = lambda v, d=0.0: d if v in (None, "") else float(v)
load = lambda n: [json.loads(l) for l in open(D / "raw/soils" / f"{n}.jsonl")]
col = {c["series"]: c for c in load("colours")}
frag, sfrag, pm = {}, {}, {r["cokey"]: (r["pmgroupname"] or "").lower() for r in load("parent")}
for r in load("frags"):
    a = frag.setdefault(r["chkey"], [0.0, 0.0])
    a[0 if F(r["fragsize_r"], 40) <= 76 else 1] += F(r["fragvol_r"])
for r in load("surffrags"):
    sfrag[r["cokey"]] = sfrag.get(r["cokey"], 0) + F(r["sfragcov_r"])
comp = {}
for f in sorted(glob.glob(str(D / "raw/ecology/sda/components_*.json"))):
    t = json.load(open(f)).get("Table") or []
    for r in t[1:]:
        r = dict(zip(t[0], r)); comp[r["cokey"]] = r
hor = {}
for r in load("horizons"):
    if (r["hzname"] or "").startswith("O") or (r["texture"] or "") in ("SPM", "PEAT", "MPM", "HPM", "MUCK", "UWB"):
        continue
    if r["cokey"] not in hor or F(r["hzdept_r"]) < F(hor[r["cokey"]]["hzdept_r"]):
        hor[r["cokey"]] = r


def params(ck, h):
    c = comp.get(ck, {})
    sand, clay = F(h["sandtotal_r"], 38) / 100, F(h["claytotal_r"], 18) / 100
    om, ec, sar = F(h["om_r"], 2), F(h["ec_r"]), F(h["sar_r"])
    gravel, cobble = frag.get(h["chkey"], [0, 0])
    name = h["compname"].replace(" family", "")
    elev = F(c.get("elev_r"), 1700)
    k = col.get(name, {})
    # zone medians of measured-optics.md where a series has no dry colour
    dry = k.get("dry") or ([0.236, 0.186, 0.134] if elev < 1500 else [0.156, 0.110, 0.070] if elev < 2000 else [0.110, 0.075, 0.046])
    playa = "playa" in name.lower()
    if playa:
        dry, clay, sand, om, ec, sar = [0.36, 0.30, 0.225], 0.45, 0.08, 0.3, 90, 120
    # surface stones: a lag gathers what the horizon holds; volume to area cover
    stony = min(1.0, (gravel * 1.0 + cobble * 0.6) / 55 + sfrag.get(ck, 0) / 120)
    p = pm.get(ck, "")
    worn = 0.75 if "lacustrine" in p else 0.65 if "alluvium" in p or "outwash" in p else 0.2 if "colluvium" in p or "residuum" in p else 0.4
    drain = (c.get("drainagecl") or "").lower()
    moist = 0.55 if "very poorly" in drain else 0.40 if drain.startswith("poorly") else 0.28 if "somewhat poorly" in drain else 0.14 if "moderately" in drain else 0.06
    salt = min(1.0, max(ec - 4, 0) / 40)
    crack = 1.0 if playa else min(1.0, max(clay - 0.22, 0) * 1.6 + 0.55 * min(sar / 60, 1) + 0.35 * salt)
    # biological crust: fine, stable, not salty, dry benches and valley (Belnap et al. 2001)
    bio = 0.0 if playa else np.clip((0.75 - abs(sand - 0.35)) * (1 - salt) * np.clip((2100 - elev) / 500, 0, 1), 0, 0.8)
    litter = 0.02 if playa else np.clip(0.30 + 0.10 * om - 0.5 * salt, 0.05, 0.8)
    # stones: quartzite and sandstone tan, limestone grey, granitic pale, by parent text
    lith = [0.235, 0.180, 0.135]
    if "limestone" in p: lith = [0.235, 0.215, 0.185]
    if "granit" in p or "quartz monzonite" in p: lith = [0.33, 0.29, 0.25]
    if "volcanic" in p or "andesite" in p or "igneous" in p: lith = [0.150, 0.125, 0.110]
    return [*dry, moist, clay, sand, stony, worn, crack, salt, bio, min(om / 8, 1), *lith, litter]


r = rasterio.open(D / "derived/ecology/aoi/mukey.tif")
mk = r.read(1)
acc = {}
for ck, h in hor.items():
    w = F(h["comppct_r"], 1)
    a = acc.setdefault(int(h["mukey"]), [0.0, np.zeros(16)])
    a[0] += w; a[1] += w * np.array(params(ck, h))
units = sorted(acc)
tab = np.array([acc[u][1] / acc[u][0] for u in units], np.float32)
ids = np.full(mk.max() + 1, 65535, np.uint16)
for i, u in enumerate(units):
    if u < len(ids): ids[u] = i
g = ids[np.maximum(mk, 0)]
near = ndimage.distance_transform_edt(g == 65535, return_distances=False, return_indices=True)
g = g[near[0], near[1]]
out = D / "derived/soils"; out.mkdir(parents=True, exist_ok=True)
with open(out / "aoi-v1.bin", "wb") as f:
    f.write(b"STWSOIL1" + struct.pack("<4I3d", g.shape[1], g.shape[0], len(units), 16, r.transform.c, r.transform.f, r.transform.a))
    f.write(tab.astype("<f4").tobytes()); f.write(g.astype("<u2").tobytes())
names = "R G B moist clay sand stony worn crack salt bio om lithR lithG lithB litter".split()
w = np.bincount(g.ravel(), minlength=len(units))
print(len(units), "units;", " ".join(f"{n} {np.average(tab[:, i], weights=w):.3f}" for i, n in enumerate(names)))
if __name__ == "__main__":
    from rasterio.warp import transform
    for n, la, lo in (("valley", 40.701214, -111.858794), ("bench", 40.706, -111.79), ("playa", 40.735, -112.13), ("mountain", 40.605, -111.7215), ("millcreek mouth", 40.69, -111.78), ("sandy", 40.56, -111.83)):
        x, y = transform("EPSG:4326", r.crs, [lo], [la]); i, j = r.index(x[0], y[0])
        print(n, [c["compname"] for c in comp.values() if int(c["mukey"]) == mk[i, j]][:4], np.round(tab[g[i, j]], 2))
