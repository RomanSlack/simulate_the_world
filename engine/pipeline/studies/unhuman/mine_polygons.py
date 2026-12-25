#!/usr/bin/env python3
"""Mapped mine ground around the Salt Lake Valley, as polygons for the human-landform mask
(data-pipeline-0007). Findings: docs/research/unhumaning-mines.md. Data, never in git.

Two public sources, one GeoJSON feature per polygon, written as it comes in:
  USGS USMIN mine waste features (dumps, tailings, slag), digitized from 7.5' and 15' sheets,
  with the date of the sheet, so the same pond can appear at several dates: take the union;
  Utah Geological Survey 1:24,000 vector maps: tailings, mine dumps, disturbed and filled land.
Usage (std only): python3 -I pipeline/studies/unhuman/mine_polygons.py OUT.geojsonl
Coordinates WGS84, 1e-6 degree. Areas are printed per source and kind.
"""
import collections
import json
import math
import sys
import urllib.parse
import urllib.request

USMIN = "https://services.arcgis.com/v01gqwM5QqNysAAi/ArcGIS/rest/services/Mine_waste_features_polygons/FeatureServer/7"
UGS = "https://webmaps.geology.utah.gov/arcgis/rest/services/GeolMap/7_5_Quads/MapServer"
BOX = "-112.27,40.42,-111.35,40.86"  # west, south, east, north
QUADS = {
    2237: ("Magna M-216DM", ("Qft", "Qfd", "Qf")),
    2193: ("Copperton M-219DM", ("Qfm", "Qfd", "Qf", "Qfl")),
    2496: ("Baileys Lake M-281DM", ("Qht", "Qh")),
    2515: ("Antelope Island South M-280DM", ("Qht", "Qh")),
    3177: ("Sugar House M-285DM", ("Qh",)),
    2259: ("Draper OFR-683DM", ("Qh",)),
    3970: ("Fort Douglas OFR-767", ("Qh",)),
    3281: ("Park City West M-297DM", ("Qhm", "Qhd", "Qh")),
    3312: ("Park City East M-296DM", ("Qhm", "Qhd", "Qhr", "Qh")),
    3295: ("Heber City M-295DM", ("Qhm", "Qhd", "Qh")),
}


def query(layer, **q):
    q.update(f="json", outSR=4326, geometryPrecision=6)
    r = urllib.request.Request(f"{layer}/query?{urllib.parse.urlencode(q)}", headers={"User-Agent": "Mozilla/5.0"})
    d = json.load(urllib.request.urlopen(r, timeout=90))
    if "features" not in d or d.get("exceededTransferLimit"):
        raise SystemExit(f"{layer}: {d.get('error', 'more features than one answer holds')}")
    return d["features"]


def features():
    for p in query(USMIN, where="1=1", geometry=BOX, geometryType="esriGeometryEnvelope", inSR=4326,
                   spatialRel="esriSpatialRelIntersects", outFields="Ftr_Type,Ftr_Name,Topo_Name,Topo_Date"):
        a = p["attributes"]
        yield f"USMIN {a['Topo_Name']}", a["Ftr_Type"], a["Topo_Date"], p["geometry"]["rings"]
    for layer, (quad, symbols) in QUADS.items():
        for sym in symbols:
            for p in query(f"{UGS}/{layer}", where=f"UnitSymbol='{sym}'", outFields="UnitName", orderByFields="OBJECTID"):
                yield f"UGS {quad}", p["attributes"]["UnitName"].strip(), None, p["geometry"]["rings"]


def hectares(rings):
    a = 0.0
    for r in rings:  # holes run the other way, so the signed sum takes them out
        x0, y0 = r[0]
        s = sum((x - x0) * (v - y0) - (u - x0) * (y - y0) for (x, y), (u, v) in zip(r, r[1:]))
        a += s / 2 * 111_320 * math.cos(math.radians(y0)) * 111_050 / 1e4
    return abs(a)


def main(out):
    total = collections.defaultdict(lambda: [0, 0.0])
    with open(out, "w") as f:
        for source, kind, date, rings in features():
            f.write(json.dumps({"type": "Feature", "properties": {"source": source, "kind": kind, "sheet_date": date},
                                "geometry": {"type": "Polygon", "coordinates": rings}}, separators=(",", ":")) + "\n")
            f.flush()
            t = total[source, kind, date]
            t[0] += 1
            t[1] += hectares(rings)
    for (source, kind, date), (n, ha) in sorted(total.items(), key=str):
        print(f"{source} | {kind} | {date or ''} | {n} | {ha:.1f} ha")


if __name__ == "__main__":
    main(sys.argv[1])
