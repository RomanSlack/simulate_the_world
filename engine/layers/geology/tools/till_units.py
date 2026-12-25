#!/usr/bin/env python3
"""Mapped glacial till of the Wasatch front, as polygons (measured Earth data, never in git).

Reads the glacial units (symbol Qg*) of the Utah Geological Survey's 1:24,000 vector maps
(Sugar House M-285DM, Draper OFR-683DM) from the survey's map service and writes one GeoJSON
feature per polygon as it comes in: python3 layers/geology/tools/till_units.py OUT.geojsonl
Coordinates WGS84 to 1e-6 degree. `code` is the index of `Till` in src/forms/till.rs.
"""
import json
import sys
import urllib.parse
import urllib.request

BASE = "https://webmaps.geology.utah.gov/arcgis/rest/services/GeolMap/7_5_Quads/MapServer"
LAYERS = {3177: "Sugar House M-285DM", 2259: "Draper OFR-683DM"}
# symbol to code: 1 moraine, 2 other till, 3 old (Dry Creek) till, 4 young blocky moraine; outwash (Qga*) is not till
CODE = {"Qgmbc": 1, "Qgmp": 1, "Qgmy": 4, "Qgbc": 2, "Qgp": 2, "Qg": 2, "Qg/Tlc": 2, "Qgmdc": 3, "Qgdc": 3}


def query(layer, **q):
    q.update(f="json", outSR=4326, geometryPrecision=6, outFields="UnitSymbol,UnitName,Description", orderByFields="OBJECTID")
    r = urllib.request.Request(f"{BASE}/{layer}/query?{urllib.parse.urlencode(q)}", headers={"User-Agent": "Mozilla/5.0"})
    d = json.load(urllib.request.urlopen(r, timeout=60))
    if "features" not in d:
        raise SystemExit(f"layer {layer}: {d.get('error')}")
    return d["features"]


def main(out):
    with open(out, "w") as f:
        for layer, quad in LAYERS.items():
            for sym, code in CODE.items():
                for p in query(layer, where=f"UnitSymbol='{sym}'"):
                    a = p["attributes"]
                    f.write(json.dumps({"type": "Feature", "properties": {"quad": quad, "code": code, "symbol": sym, "name": a["UnitName"], "text": a["Description"]},
                                        "geometry": {"type": "Polygon", "coordinates": p["geometry"]["rings"]}}, separators=(",", ":")) + "\n")
                    f.flush()


if __name__ == "__main__":
    main(sys.argv[1])
