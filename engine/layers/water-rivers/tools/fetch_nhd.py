"""water-rivers-0001: fetch NHDPlus HR network flowlines and waterbodies for the Salt Lake region.

Source: USGS NHDPlus High Resolution map service (public domain),
https://hydro.nationalmap.gov/arcgis/rest/services/NHDPlus_HR/MapServer
  layer 3 NetworkNHDFlowline (with value-added attributes: totdasqkm, slope, streamorde, qama, ...)
  layer 9 NHDWaterbody

Each page of up to 2,000 features is written to its own GeoJSON file the moment it arrives, and a
rerun skips pages already on disk (AGENTS rule: save results as you go). Output:
$STW_DATA/raw/water-rivers/nhdplus_hr/<layer>/page_<offset>.geojson plus manifest.json.

Run: /data/stw/tools/venv-rivers/bin/python -I fetch_nhd.py [--bbox W,S,E,N]
"""
import argparse
import hashlib
import json
import os
import time
import urllib.parse
import urllib.request

BASE = "https://hydro.nationalmap.gov/arcgis/rest/services/NHDPlus_HR/MapServer"
LAYERS = {"flowline": 3, "waterbody": 9}
BBOX = (-112.25, 40.40, -111.48, 40.90)  # Dive AOI plus the Wasatch catchments to the divide
PAGE = 2000


def get(url, tries=4):
    for k in range(tries):
        try:
            req = urllib.request.Request(url, headers={"User-Agent": "stw-pipeline/0.1"})
            with urllib.request.urlopen(req, timeout=180) as r:
                return r.read()
        except Exception as e:  # network hiccups: back off and retry
            if k == tries - 1:
                raise
            time.sleep(5 * (k + 1))
            print("retry", e)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bbox", default=",".join(map(str, BBOX)))
    a = ap.parse_args()
    root = os.path.join(os.environ.get("STW_DATA", "/data/stw"), "raw/water-rivers/nhdplus_hr")
    manifest = {"source": BASE, "licence": "public domain (USGS)", "bbox_wgs84": a.bbox,
                "fetched": time.strftime("%Y-%m-%d"), "layers": {}}
    for name, lid in LAYERS.items():
        d = os.path.join(root, name)
        os.makedirs(d, exist_ok=True)
        files, off = [], 0
        while True:
            fn = os.path.join(d, f"page_{off:06d}.geojson")
            if not os.path.exists(fn):
                q = {"where": "1=1", "geometry": a.bbox, "geometryType": "esriGeometryEnvelope",
                     "inSR": 4326, "spatialRel": "esriSpatialRelIntersects", "outFields": "*",
                     "outSR": 4326, "returnZ": "false", "f": "geojson",
                     "resultOffset": off, "resultRecordCount": PAGE, "orderByFields": "OBJECTID"}
                raw = get(f"{BASE}/{lid}/query?" + urllib.parse.urlencode(q))
                js = json.loads(raw)
                if "features" not in js:
                    raise SystemExit(f"bad page {name} {off}: {raw[:300]!r}")
                with open(fn + ".tmp", "wb") as f:
                    f.write(raw)
                os.replace(fn + ".tmp", fn)
            raw = open(fn, "rb").read()
            n = len(json.loads(raw)["features"])
            files.append({"file": os.path.basename(fn), "features": n,
                          "sha256": hashlib.sha256(raw).hexdigest()})
            print(name, off, n, flush=True)
            if n < PAGE:
                break
            off += PAGE
        manifest["layers"][name] = {"layer_id": lid, "pages": files,
                                    "features": sum(p["features"] for p in files)}
    with open(os.path.join(root, "manifest.json"), "w") as f:
        json.dump(manifest, f, indent=1)


if __name__ == "__main__":
    main()
