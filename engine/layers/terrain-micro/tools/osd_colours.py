#!/usr/bin/env python3
"""Dry and moist surface colour of every soil series in the study area (linear Rec.709).

Source: USDA-NRCS Official Soil Series Descriptions through the SoilWeb API (UC Davis). Same
method as layers/materials/tools/soil_series_rgb.py (Munsell renotation, illuminant C to D65),
for all series in $STW_DATA/raw/soils/horizons.jsonl. Needs colour-science. Appends one line per
series to $STW_DATA/raw/soils/colours.jsonl as it comes back; a rerun skips what is there.
"""
import json, os, pathlib, time, urllib.parse, urllib.request, warnings
warnings.filterwarnings("ignore")
import colour
import numpy as np

D = pathlib.Path(os.environ.get("STW_DATA", "/data/stw")) / "raw/soils"
XYZ_TO_709 = np.linalg.inv(np.array([[0.4124564, 0.3575761, 0.1804375], [0.2126729, 0.7151522, 0.0721750], [0.0193339, 0.1191920, 0.9503041]]))
CCS = colour.CCS_ILLUMINANTS["CIE 1931 2 Degree Standard Observer"]


def munsell_rgb(hue, value, chroma):
    s = f"N{value}" if hue == "N" or not chroma else f"{hue} {value}/{chroma}"
    xyz = colour.xyY_to_XYZ(colour.munsell_colour_to_xyY(s))
    return XYZ_TO_709 @ colour.chromatic_adaptation(xyz, colour.xy_to_XYZ(CCS["C"]), colour.xy_to_XYZ(CCS["D65"]), transform="Bradford")


names = sorted({json.loads(l)["compname"].replace(" family", "") for l in open(D / "horizons.jsonl")})
out = D / "colours.jsonl"
done = {json.loads(l)["series"] for l in open(out)} if out.exists() else set()
with open(out, "a") as f:
    for n in names:
        if n in done:
            continue
        r = {"series": n}
        try:
            url = "https://casoilresource.lawr.ucdavis.edu/api/soil-series.php?q=all&s=" + urllib.parse.quote(n.lower())
            d = json.load(urllib.request.urlopen(url, timeout=30))
            hz = next((h for h in (d.get("hz") or []) if not h["hzname"].startswith("O")), None)
            for st in ("dry", "wet"):
                m = [hz[f"matrix_{st}_color_{k}"] for k in ("hue", "value", "chroma")] if hz else [None] * 3
                if m[0] is not None and m[1] is not None:
                    r[st] = [round(float(x), 4) for x in munsell_rgb(*m)]
                    r[st + "_munsell"] = f"{m[0]} {m[1]}/{m[2]}"
        except Exception as e:
            r["error"] = type(e).__name__
        f.write(json.dumps(r) + "\n")
        f.flush()
        time.sleep(0.25)
