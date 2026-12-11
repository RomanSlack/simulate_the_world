#!/usr/bin/env python3
"""Fetch JPL Horizons reference ephemerides for stw-celestial tests.

Writes the raw Horizons responses to $STW_DATA/raw/celestial/horizons/ (not
git) and compact CSV fixtures to layers/celestial/tests/fixtures/ (git).

Reference: JPL Horizons API, ephemeris DE441 (Park et al. 2021, AJ 161:105).
Quantities: 2 = airless apparent RA/Dec of date (true equator, true equinox),
4 = airless apparent azimuth/elevation, 20 = observer range (au).

Run: python3 -I layers/celestial/tools/fetch_horizons.py
"""

import os
import sys
import urllib.parse
import urllib.request

API = "https://ssd.jpl.nasa.gov/api/horizons.api"
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, "..", "tests", "fixtures")
RAW = os.path.join(os.environ.get("STW_DATA", "/data/stw"), "raw", "celestial", "horizons")

# Twin Peaks (Wasatch), the Dive's landing site. Height used as ellipsoidal.
TWIN_PEAKS = "-111.660,40.659,3.456"  # E-lon deg, lat deg, h km


def query(params, raw_name):
    path = os.path.join(RAW, raw_name)
    if os.path.exists(path):  # rerun skips what is already saved
        with open(path) as f:
            return f.read()
    base = {
        "format": "text",
        "OBJ_DATA": "'NO'",
        "MAKE_EPHEM": "'YES'",
        "EPHEM_TYPE": "'OBSERVER'",
        "ANG_FORMAT": "'DEG'",
        "CSV_FORMAT": "'YES'",
        "EXTRA_PREC": "'YES'",
        "CAL_FORMAT": "'JD'",
    }
    base.update(params)
    url = API + "?" + urllib.parse.urlencode(base)
    with urllib.request.urlopen(url, timeout=120) as r:
        text = r.read().decode()
    if "$$SOE" not in text:
        sys.exit(f"Horizons error for {raw_name}:\n{text[:2000]}")
    with open(path, "w") as f:
        f.write(text)
    return text


def rows(text):
    body = text.split("$$SOE")[1].split("$$EOE")[0]
    for line in body.strip().splitlines():
        yield [c.strip() for c in line.split(",")]


def main():
    os.makedirs(RAW, exist_ok=True)
    os.makedirs(FIXTURES, exist_ok=True)

    # Geocentric apparent RA/Dec of date, TT, 1950 to 2050 every 1753 h (73.04 d,
    # an irregular step so lunar phases and anomalies are sampled evenly).
    for body, name in (("10", "sun"), ("301", "moon")):
        text = query(
            {
                "COMMAND": f"'{body}'",
                "CENTER": "'500@399'",
                "START_TIME": "'1950-01-01'",
                "STOP_TIME": "'2050-01-01'",
                "STEP_SIZE": "'1753h'",
                "TIME_TYPE": "'TT'",
                "QUANTITIES": "'2,20'",
            },
            f"geo_{name}.txt",
        )
        out = os.path.join(FIXTURES, f"horizons_geo_{name}.csv")
        with open(out, "w") as f:
            f.write(f"# JPL Horizons (DE441), geocentric airless apparent RA/Dec of date, body {body}\n")
            f.write("# jd_tt,ra_deg,dec_deg,delta_au\n")
            for c in rows(text):
                # c: jd, solar flag, lunar flag, ra, dec, delta, deldot
                f.write(f"{c[0]},{c[3]},{c[4]},{c[5]}\n")

    # Topocentric azimuth/elevation at Twin Peaks, UTC, local midnight to midnight
    # (MST = UTC-7) every 10 min, on a December solstice, March equinox and June
    # solstice. UT1-UTC for each day (IERS finals2000A) goes in the header.
    days = (
        ("2025-12-21 07:00", "2025-12-22 07:00", 0.0767850),
        ("2026-03-20 07:00", "2026-03-21 07:00", 0.0575113),
        ("2026-06-21 07:00", "2026-06-22 07:00", 0.0116559),
    )
    for body, name in (("10", "sun"), ("301", "moon")):
        out = os.path.join(FIXTURES, f"horizons_topo_twin_peaks_{name}.csv")
        with open(out, "w") as f:
            f.write(f"# JPL Horizons (DE441), airless apparent az/el at Twin Peaks {TWIN_PEAKS} (E-lon,lat,h km), body {body}\n")
            f.write("# jd_utc,ut1_minus_utc_s,az_deg,el_deg,delta_au\n")
            for start, stop, dut1 in days:
                text = query(
                    {
                        "COMMAND": f"'{body}'",
                        "CENTER": "'coord@399'",
                        "COORD_TYPE": "'GEODETIC'",
                        "SITE_COORD": f"'{TWIN_PEAKS}'",
                        "START_TIME": f"'{start}'",
                        "STOP_TIME": f"'{stop}'",
                        "STEP_SIZE": "'10m'",
                        "QUANTITIES": "'4,20'",
                    },
                    f"topo_{name}_{start[:10]}.txt",
                )
                for c in rows(text):
                    f.write(f"{c[0]},{dut1},{c[3]},{c[4]},{c[5]}\n")


if __name__ == "__main__":
    main()
