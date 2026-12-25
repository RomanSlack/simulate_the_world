#!/usr/bin/env python3
"""Rock formation of every level-18 cell of the rock field (ADR 0253).

A side file: the rock field itself (derived/geology/rock/v21q) is only read, for its page list and
lithology. Best map first:
  1:24,000   UGS M-285DM Sugar House, OFR-683DM Draper and OFR-767 Fort Douglas, polygons of the UGS map service
  1:100,000  Bryant 1990, USGS I-1944 Salt Lake City 30 x 60, polygons through the Macrostrat API
The state map (SGMC, 1:500,000) puts Big Cottonwood, Mineral Fork and Mutual into one unit and all
intrusions into another, so it cannot name them.

  build_formation.py fetch SCRATCH          every reply is kept, a second run asks only for what is missing
  build_formation.py build SCRATCH OUT_DIR  writes OUT_DIR/F18.form and formation.json

F18.form: "STWFRM01", u32 n pages, n x (face, pi, pj), n x 4096 u8 (rows j): formation code, see CODE;
0 = no map, or map and field disagree on bedrock against loose ground, or the map's class has no
rock colour yet (the field keeps its class).
"""
import json
import os
import struct
import sys
import time
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "terrain/tools"))
from build_pages import cell_latlon  # noqa: E402

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
ROCK = Path(os.environ.get("STW_GEOLOGY_ROCK", STW / "derived/geology/rock/v21q"))
UGS = "https://webmaps.geology.utah.gov/arcgis/rest/services/GeolMap/7_5_Quads/MapServer/%d/query?"
SHEETS = {"OFR-767DM Fort Douglas": 3970, "M-285DM Sugar House": 3177, "OFR-683DM Draper": 2259}
MACRO = "https://macrostrat.org/api/v2/geologic_units/map?lat=%.5f&lng=%.5f&scale=large&format=geojson"
BRYANT = 251
BOX = (40.50, 40.78, -111.87, -111.52)  # lat0, lat1, lon0, lon1: the mountains of the Valley View (the sheet starts at 40.5)
STEP = 0.5 / 3600.0  # raster step (degrees), about 15 m

# code = class | variant << 4: class is the field's lithology id, variant 1..7 the formation in it.
# Argillites of the quartzite formations stay in class 2: class 4 has no rock colour in the field.
CODE = {
    "tintic": 2 | 1 << 4, "mutual": 2 | 2 << 4, "big-cottonwood-quartzite": 2 | 3 << 4,
    "big-cottonwood-argillite": 2 | 4 << 4, "mineral-fork": 2 | 5 << 4, "weber": 2 | 6 << 4, "nugget": 2 | 7 << 4,
    "cambrian-limestone": 3 | 1 << 4, "mississippian-limestone": 3 | 2 << 4, "pennsylvanian-limestone": 3 | 3 << 4,
    "park-city": 3 | 4 << 4, "thaynes": 3 | 5 << 4, "twin-creek": 3 | 6 << 4,
    "ophir": 4 | 1 << 4, "doughnut": 4 | 2 << 4, "red-beds": 4 | 3 << 4,
    "little-cottonwood": 5 | 1 << 4, "alta": 5 | 2 << 4, "clayton-peak": 5 | 3 << 4,
    "little-willow": 7 | 1 << 4,
    "alluvium": 1 | 1 << 4, "fan": 1 | 2 << 4, "till": 1 | 3 << 4, "bonneville-gravel": 1 | 4 << 4,
    "bonneville-fine": 1 | 5 << 4, "talus": 1 | 6 << 4, "landslide": 1 | 7 << 4,
}
# start of the unit symbol on the 1:24,000 sheets, longest match first
SYMBOL = {
    "Ct": "tintic", "Zm": "mutual", "Zbcq": "big-cottonwood-quartzite", "Zbcs": "big-cottonwood-argillite", "Zmf": "mineral-fork",
    "PPw": "weber", "Jn": "nugget", "JTRn": "nugget", "Zbc": "big-cottonwood-quartzite", "Jt": "twin-creek", "Cm": "cambrian-limestone", "MDf": "mississippian-limestone",
    "Mg": "mississippian-limestone", "Md": "mississippian-limestone", "Mh": "mississippian-limestone", "Ml": "mississippian-limestone",
    "Mdo": "doughnut", "Prv": "pennsylvanian-limestone", "Pp": "park-city", "TRt": "thaynes", "TRw": "red-beds", "TRa": "red-beds",
    "Co": "ophir", "Tlc": "little-cottonwood", "ZYlw": "little-willow", "Qal": "alluvium", "Qat": "alluvium", "Qac": "alluvium",
    "Qaf": "fan", "Qg": "till", "Qlg": "bonneville-gravel", "Qld": "bonneville-gravel", "Qls": "bonneville-fine", "Qlf": "bonneville-fine",
    "Qmt": "talus", "Qct": "talus", "Qmd": "fan", "Qms": "landslide", "Qmc": "landslide", "Qc": "landslide",
}
# part of the unit name on Bryant's map, first match wins
NAME = [
    ("Tintic", "tintic"), ("Mutual", "mutual"), ("Quartzite of Big Cottonwood", "big-cottonwood-quartzite"),
    ("Shale and siltstone of Big Cottonwood", "big-cottonwood-argillite"), ("Big Cottonwood", "big-cottonwood-quartzite"),
    ("Mineral Fork", "mineral-fork"), ("Weber", "weber"), ("Nugget", "nugget"), ("Gartra", "nugget"), ("Maxfield", "cambrian-limestone"),
    ("Fitchville", "mississippian-limestone"), ("Gardison", "mississippian-limestone"), ("Deseret", "mississippian-limestone"),
    ("Humbug", "mississippian-limestone"), ("Doughnut", "doughnut"), ("Round Valley", "pennsylvanian-limestone"),
    ("Park City", "park-city"), ("Thaynes", "thaynes"), ("Twin Creek", "twin-creek"), ("Ophir", "ophir"), ("Woodside", "red-beds"),
    ("Ankareh", "red-beds"), ("Granodiorite", "alta"), ("uartz monzonite", "little-cottonwood"), ("Monzonite", "clayton-peak"),
    ("Little Willow", "little-willow"), ("Talus", "talus"), ("Rock glacier", "talus"), ("Till", "till"), ("lacial", "till"),
    ("Sand and gravel deposits of", "bonneville-gravel"), ("Silt and clay deposits", "bonneville-fine"),
    ("fan", "fan"), ("Landslide", "landslide"), ("Colluvium", "landslide"), ("lluvium", "alluvium"), ("Terrace", "alluvium"),
]


def log(*a):
    print(time.strftime("%H:%M:%S"), *a, flush=True)


def get(url):
    for k in range(4):
        try:
            with urllib.request.urlopen(url, timeout=60) as r:
                return json.load(r)
        except Exception as e:
            err = e
            time.sleep(2 + 3 * k)
    log("failed:", err, url[:120])
    return None


def grid():
    from rasterio.transform import from_origin
    la0, la1, lo0, lo1 = BOX
    return int((la1 - la0) / STEP), int((lo1 - lo0) / STEP), from_origin(lo0, la1, STEP, STEP)


def burn(shapes):
    from rasterio import features
    h, w, tr = grid()
    return features.rasterize(shapes, out_shape=(h, w), transform=tr, fill=0, dtype="int32") if shapes else np.zeros((h, w), np.int32)


def bryant_units(scratch):
    p = scratch / "bryant.jsonl"
    units, asked = {}, set()
    for line in open(p) if p.exists() else []:
        r = json.loads(line)
        asked.add(tuple(r["at"]))
        for f in r["units"]:
            units[f["properties"]["map_id"]] = f
    return units, asked


def fetch(scratch):
    scratch.mkdir(parents=True, exist_ok=True)
    for name, layer in SHEETS.items():
        for off in range(0, 20000, 500):
            p = scratch / f"ugs_{layer}_{off}.json"
            if not p.exists():
                d = get(UGS % layer + urllib.parse.urlencode({"where": "1=1", "outFields": "UnitSymbol,UnitName", "outSR": 4326,
                        "orderByFields": "OBJECTID", "resultOffset": off, "resultRecordCount": 500, "geometryPrecision": 6, "f": "geojson"}))
                if d is None or "features" not in d:
                    sys.exit(f"{name}: no reply at {off}: {str(d)[:200]}")
                p.write_text(json.dumps(d))
            n = len(json.loads(p.read_text())["features"])
            if n < 500:
                log(name, "done,", off + n, "polygons")
                break
    h, w, _ = grid()
    rng = np.random.default_rng(1)  # which holes to ask about; the result does not depend on it once they are filled
    for rnd in range(14):
        units, asked = bryant_units(scratch)
        ras = burn([(f["geometry"], 1) for f in units.values()])
        hole = np.argwhere(ras == 0)
        log(f"Bryant round {rnd}: {len(units)} polygons, not covered {len(hole) / ras.size:.4f}")
        if len(hole) < 0.002 * ras.size:
            break
        pick = hole[rng.choice(len(hole), min(150, len(hole)), replace=False)]
        pts = [(round(BOX[1] - (r + 0.5) * STEP, 5), round(BOX[2] + (c + 0.5) * STEP, 5)) for r, c in pick]
        pts = [p for p in pts if p not in asked]
        with ThreadPoolExecutor(6) as ex, open(scratch / "bryant.jsonl", "a") as out:
            for p, d in zip(pts, ex.map(lambda p: get(MACRO % p), pts)):
                if d is None:
                    continue
                fs = [f for f in d["success"]["data"]["features"] if f["properties"]["source_id"] == BRYANT]
                out.write(json.dumps({"at": p, "units": fs}) + "\n")
                out.flush()


def build(scratch, out):
    keys = list(CODE)
    unknown = {}

    def index(key, label):
        if key is None:
            unknown[label] = unknown.get(label, 0) + 1
        return 0 if key is None else keys.index(key) + 1

    units, _ = bryant_units(scratch)
    ras = burn([(f["geometry"], index(next((k for s, k in NAME if s in f["properties"]["name"]), None), f["properties"]["name"]) or 999)
                for f in units.values()])
    source = (ras > 0).astype(np.uint8)
    for layer in SHEETS.values():
        shapes = []
        for p in sorted(scratch.glob(f"ugs_{layer}_*.json")):
            for f in json.loads(p.read_text())["features"]:
                sym = (f["properties"]["UnitSymbol"] or "").replace("?", "")
                key = next((SYMBOL[sym[:n]] for n in range(len(sym), 1, -1) if sym[:n] in SYMBOL), None)
                if f["geometry"]:
                    shapes.append((f["geometry"], index(key, sym) or 999))
        fine = burn(shapes)
        ras = np.where(fine > 0, fine, ras)
        source = np.where(fine > 0, 2, source).astype(np.uint8)
    ras[ras == 999] = 0
    log("units without a formation (polygons):", unknown)

    raw = (ROCK / "R18.pages").read_bytes()
    n = struct.unpack("<I", raw[12:16])[0]
    pages = np.frombuffer(raw, "<u4", 3 * n, 20).reshape(n, 3)
    cells = np.frombuffer(raw, np.uint8, n * 4096 * 4, 20 + 12 * n).reshape(n, 4096, 4)
    lith, frac = (cells[..., 3] & 15).astype(int), cells[..., 0] / 255.0
    code = np.array([0] + [CODE[k] for k in keys], np.uint8)
    form, src = np.zeros((n, 4096), np.uint8), np.zeros((n, 4096), np.uint8)
    h, w, _ = grid()
    cj, ci = np.mgrid[0:64, 0:64]
    for k, (face, pi, pj) in enumerate(pages):
        lat, lon = cell_latlon(int(face), 18, ci + 64 * int(pi), cj + 64 * int(pj))
        r, c = np.floor((BOX[1] - lat) / STEP).astype(int), np.floor((lon - BOX[2]) / STEP).astype(int)
        ok = (r >= 0) & (r < h) & (c >= 0) & (c < w)
        form[k][ok.ravel()] = code[ras[r[ok], c[ok]]]
        src[k][ok.ravel()] = source[r[ok], c[ok]]
    mapped = form > 0
    rock_map, rock_field = (form & 15) >= 2, lith >= 2
    clash = mapped & (rock_map != rock_field)
    # classes without a rock colour in the field (shale, metamorphic) draw no rock: no cell moves into them
    dark = mapped & ~clash & ((form & 15) != lith) & np.isin(form & 15, [4, 7])
    clash |= dark
    stats = {
        "cells": int(form.size), "in_box": int((src > 0).sum()), "from_24k": int((src == 2).sum()), "with_formation": int(mapped.sum()),
        "bedrock_against_loose": int((clash & ~dark).sum()), "kept_for_want_of_a_colour": int(dark.sum()), "class_changed": int((mapped & ~clash & ((form & 15) != lith)).sum()),
        "cells_per_formation": {k: int(((form == CODE[k]) & ~clash).sum()) for k in keys},
        "rock_cells": {k: round(float(frac[(form == CODE[k]) & ~clash].sum()), 1) for k in keys},
    }
    form[clash] = 0
    out.mkdir(parents=True, exist_ok=True)
    (out / "F18.form").write_bytes(b"STWFRM01" + struct.pack("<I", n) + pages.astype("<u4").tobytes() + form.tobytes())
    (out / "formation.json").write_text(json.dumps({"codes": CODE, "stats": stats, "sources": list(SHEETS) + ["USGS I-1944 (Bryant 1990) via Macrostrat"]}, indent=1))
    log(json.dumps(stats, indent=1))


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "fetch":
        fetch(Path(sys.argv[2]))
    elif len(sys.argv) == 4 and sys.argv[1] == "build":
        build(Path(sys.argv[2]), Path(sys.argv[3]))
    else:
        sys.exit(__doc__)
