#!/usr/bin/env python3
"""Official dry and moist colours of the local soil series, as linear Rec.709.

Source: USDA-NRCS Official Soil Series Descriptions through the SoilWeb API (UC Davis,
casoilresource.lawr.ucdavis.edu/api/soil-series.php?q=all&s=NAME). Field colours are Munsell
chips read on dry and on moistened soil; the renotation (Newhall, Nickerson and Judd 1943) is for
illuminant C, adapted to D65 (Bradford). Needs `pip install colour-science`.
Writes layers/materials/data/soil_series_rgb.csv, one row as each series comes back.
"""
import csv
import json
import pathlib
import urllib.parse
import urllib.request
import warnings

warnings.filterwarnings("ignore")
import colour  # noqa: E402

from spectra_to_rgb import XYZ_TO_709  # noqa: E402

VALLEY = "Saltair Bramwell Jordan Lasil Decker Taylorsville Bingham Hillfield Timpanogos Welby Parleys Magna Chipman Ironton Kidman Logan Draper".split()
FOOTHILL = [s.replace("-", " ") for s in "Harkers Wallsburg Horrocks Gappmayer Bradshaw Manila Dry-Creek Van-Wagoner Red-Rock Wasatch Kilburn".split()]
MOUNTAIN = [s.replace("-", " ") for s in "Agassiz Fewkes Hades Lucky-Star Parkcity Starley Flygare Scout Dateman".split()]
OUT = pathlib.Path(__file__).resolve().parents[1] / "data/soil_series_rgb.csv"
CCS = colour.CCS_ILLUMINANTS["CIE 1931 2 Degree Standard Observer"]


def munsell_rgb(hue, value, chroma):
    s = f"N{value}" if hue == "N" or not chroma else f"{hue} {value}/{chroma}"
    xyz = colour.xyY_to_XYZ(colour.munsell_colour_to_xyY(s))
    return XYZ_TO_709 @ colour.chromatic_adaptation(xyz, colour.xy_to_XYZ(CCS["C"]), colour.xy_to_XYZ(CCS["D65"]), transform="Bradford")


def main():
    with open(OUT, "w", newline="") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow("zone series family state munsell r g b".split())
        for zone, names in (("valley", VALLEY), ("foothill", FOOTHILL), ("mountain", MOUNTAIN)):
            for name in names:
                url = "https://casoilresource.lawr.ucdavis.edu/api/soil-series.php?q=all&s=" + urllib.parse.quote(name.lower())
                try:
                    d = json.load(urllib.request.urlopen(url, timeout=30))
                except (OSError, ValueError) as e:
                    print("skip", name, e)
                    continue
                if not d.get("hz"):
                    print("no horizons", name)
                    continue
                # the first mineral horizon: what shows at the surface once litter is gone
                hz = next((h for h in d["hz"] if not h["hzname"].startswith("O")), None)
                for state in ("dry", "wet"):
                    m = [hz[f"matrix_{state}_color_{k}"] for k in ("hue", "value", "chroma")]
                    if m[0] is None or m[1] is None:
                        continue
                    try:
                        rgb = munsell_rgb(*m)
                    except Exception as e:  # colour rejects chips outside the renotation
                        print("skip", name, m, type(e).__name__)
                        continue
                    w.writerow([zone, name, d["site"][0]["family"], state, f"{m[0]} {m[1]}/{m[2]}", *(f"{x:.4f}" for x in rgb)])
                    f.flush()


if __name__ == "__main__":
    main()
