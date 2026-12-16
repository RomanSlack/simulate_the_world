"""S10: fetch measured soil and geology for the three ground sites.

Every response is cached under $STW_DATA/raw/s10_soil/ the moment it arrives
and skipped on rerun.

Sources and licences:
  - SSURGO map unit and component list at a point, through UC Davis SoilWeb
    (reflector_api/soils.php, list_components.php). SSURGO is USDA NRCS data,
    public domain (US government work).
  - Official Series Descriptions (horizon depths, Munsell dry and moist colour,
    texture class, rock fragment class) through the SoilWeb soil-series API.
    OSDs are USDA NRCS, public domain.
  - SSURGO tabular detail (horizon sand subclasses, chfrags, cosurffrags) through
    NRCS Soil Data Access (SDA). Public domain. SDA timed out on every query on
    2026-12-10 (even "SELECT TOP 2 ... FROM mapunit"); the script tries it and
    records the failure, so a later rerun fills it in.
  - ISRIC SoilGrids 2.0 (CC BY 4.0): coarse fragments (cfvo), sand, silt, clay,
    SOC, bulk density at 0-5 and 5-15 cm.
  - Macrostrat geologic map units (CC BY 4.0): lithology at the point.

Usage: python3 -I fetch_soil.py
"""

import html
import json
import os
import re
import sys
import time
import urllib.parse
import urllib.request

DATA = os.environ.get("STW_DATA", "/data/stw")
OUT = os.path.join(DATA, "raw", "s10_soil")
SDA = "https://sdmdataaccess.sc.egov.usda.gov/Tabular/post.rest"
SOILWEB = "https://casoilresource.lawr.ucdavis.edu"

# Picked after probing candidate points with SoilWeb (see README, "Sites").
SITES = {
    # Broads Fork cirque under Twin Peaks, 3,000 m: SSURGO maps it as Rock outcrop
    "talus": {"lon": -111.7215, "lat": 40.6050, "label": "Alpine talus, Broads Fork Twin Peaks cirque"},
    # Ferguson Canyon foothills, Gambel oak, Hades-Agassiz-Rock outcrop complex
    "oak": {"lon": -111.7720, "lat": 40.6420, "label": "Gambel oak foothill slope, Ferguson Canyon"},
    # Little Cottonwood Canyon mouth, Harkers soils on alluvial fans
    "fan": {"lon": -111.7900, "lat": 40.5780, "label": "Alluvial fan, Little Cottonwood Canyon mouth"},
}


def cached(name, fetch, ext="json"):
    path = os.path.join(OUT, f"{name}.{ext}")
    if os.path.exists(path):
        with open(path) as f:
            return json.load(f) if ext == "json" else f.read()
    data = fetch()
    tmp = path + ".tmp"
    with open(tmp, "w") as f:
        if ext == "json":
            json.dump(data, f, indent=1)
        else:
            f.write(data)
    os.replace(tmp, path)
    return data


def http(url, body=None, tries=3, timeout=90):
    last = None
    for i in range(tries):
        try:
            req = urllib.request.Request(url, data=body, headers={"Content-Type": "application/json", "User-Agent": "stw-s10-spike/0.1"})
            with urllib.request.urlopen(req, timeout=timeout) as r:
                return r.read().decode("utf-8", "replace")
        except Exception as e:  # noqa: BLE001
            last = e
            print(f"  retry {i + 1}: {str(e)[:120]}", file=sys.stderr)
            time.sleep(2 * (i + 1))
    raise RuntimeError(f"failed {url}: {last}")


def strip_tags(s):
    s = re.sub(r"<[^>]+>", "\n", s)
    lines = [html.unescape(x).strip() for x in s.split("\n")]
    return [x for x in lines if x]


def soilweb_mapunit(lon, lat):
    txt = http(f"{SOILWEB}/soil_web/reflector_api/soils.php?what=mapunit&lat={lat}&lon={lon}")
    cells = strip_tags(txt.split("record", 1)[1]) if "record" in txt else []
    mk = re.search(r"mukey=(\d+)", txt)
    # columns: ogc_fid, areasymbol, musym, mukey link
    return {"areasymbol": cells[2], "musym": cells[3], "mukey": int(mk.group(1))} if mk and len(cells) >= 4 else {}


def soilweb_components(mukey):
    txt = http(f"{SOILWEB}/soil_web/list_components.php?iframe=TRUE&mukey={mukey}")
    lines = strip_tags(txt)
    comps = []
    # a component is a name line followed by a "(NN%)" line, then detail lines
    for i in range(1, len(lines)):
        m = re.match(r"^\((\d+)%\)$", lines[i])
        if m:
            detail = []
            for ln in lines[i + 1:]:
                if re.match(r"^\(\d+%\)$", ln) or ln.startswith("SSA"):
                    break
                detail.append(ln)
            comps.append({"name": lines[i - 1], "pct": int(m.group(1)), "detail": detail[:-1] if len(detail) > 1 else detail})
    esd = re.findall(r'href="(https://edit\.sc\.egov\.usda\.gov/catalogs/esd/[^"]+)"', txt)
    return {"muname": lines[1] if len(lines) > 1 else "", "components": comps, "ecological_sites": esd, "lines": lines[:40]}


def osd(series):
    q = urllib.parse.quote(series.lower())
    return json.loads(http(f"{SOILWEB}/api/soil-series.php?q=site_hz&s={q}"))


def sda(query):
    body = json.dumps({"format": "JSON+COLUMNNAME", "query": query}).encode()
    txt = http(SDA, body, tries=2, timeout=120)
    if txt.lstrip().startswith("<"):
        raise RuntimeError("SDA: " + " ".join(strip_tags(txt))[:200])
    rows = json.loads(txt).get("Table", []) if txt.strip() else []
    return [dict(zip(rows[0], r)) for r in rows[1:]] if rows else []


def sda_detail(mukey):
    comps = sda(f"SELECT cokey, compname, comppct_r, slope_r, localphase, taxclname FROM component WHERE mukey = {mukey} ORDER BY comppct_r DESC")
    for c in comps:
        ck = c["cokey"]
        c["horizons"] = sda(
            "SELECT chkey, hzname, hzdept_r, hzdepb_r, sandtotal_r, sandvc_r, sandco_r, sandmed_r, sandfine_r, sandvf_r, "
            f"silttotal_r, claytotal_r, om_r, fraggt10_r, frag3to10_r, sieveno4_r, sieveno10_r FROM chorizon WHERE cokey = {ck} ORDER BY hzdept_r"
        )
        for h in c["horizons"]:
            h["frags"] = sda(f"SELECT fragvol_r, fragkind, fragsize_l, fragsize_r, fragsize_h, fragshp, fraground FROM chfrags WHERE chkey = {h['chkey']}")
        c["surface_frags"] = sda(f"SELECT sfragcov_r, sfragkind, sfragsize_l, sfragsize_r, sfragsize_h, sfragshp, sfraground FROM cosurffrags WHERE cokey = {ck}")
    return comps


def soilgrids(lon, lat):
    props = "&".join(f"property={p}" for p in ["cfvo", "sand", "silt", "clay", "soc", "bdod"])
    return json.loads(http(f"https://rest.isric.org/soilgrids/v2.0/properties/query?lon={lon}&lat={lat}&{props}&depth=0-5cm&depth=5-15cm&value=mean&value=Q0.05&value=Q0.95"))


def macrostrat(lon, lat):
    return json.loads(http(f"https://macrostrat.org/api/v2/geologic_units/map?lat={lat}&lng={lon}&scale=large"))


def main():
    os.makedirs(OUT, exist_ok=True)
    status = {}
    for name, s in SITES.items():
        lon, lat = s["lon"], s["lat"]
        print(name, lon, lat)
        mu = cached(f"{name}_mapunit", lambda: soilweb_mapunit(lon, lat))
        comps = cached(f"{name}_components", lambda: soilweb_components(mu["mukey"]))
        for c in comps["components"]:
            nm = c["name"]
            if nm.lower() in ("rock outcrop", "rock land", "stony land", "unnamed soils", "rubble land"):
                continue
            series = nm.replace(" family", "")
            try:
                cached(f"osd_{series.lower().replace(' ', '_')}", lambda: osd(series))
            except RuntimeError as e:
                print("  osd failed:", e)
        cached(f"{name}_soilgrids", lambda: soilgrids(lon, lat))
        cached(f"{name}_macrostrat", lambda: macrostrat(lon, lat))
        try:
            cached(f"{name}_sda_mukey{mu['mukey']}", lambda: sda_detail(mu["mukey"]))
            status[name] = "sda ok"
        except RuntimeError as e:
            status[name] = f"sda unavailable: {str(e)[:120]}"
            print(" ", status[name])
    manifest = {
        "fetched_by": "spikes/s10-ground-surface/py/fetch_soil.py",
        "date": time.strftime("%Y-%m-%d"),
        "sites": SITES,
        "sda_status": status,
        "licences": {
            "ssurgo_osd_via_soilweb_and_sda": "Public domain (USDA NRCS); SoilWeb is UC Davis CSRL's interface",
            "soilgrids": "CC BY 4.0 (ISRIC World Soil Information)",
            "macrostrat": "CC BY 4.0 (Macrostrat); map source cited in each response",
        },
    }
    with open(os.path.join(OUT, "manifest.json"), "w") as f:
        json.dump(manifest, f, indent=1)
    print(json.dumps(status, indent=1))


if __name__ == "__main__":
    main()
