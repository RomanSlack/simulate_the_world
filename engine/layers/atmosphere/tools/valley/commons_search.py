#!/usr/bin/env python3
"""Clean-day reference photo candidates from Wikimedia Commons (atmosphere-0014). Evaluation only.

    python3 -I commons_search.py OUTDIR            # metadata (resumable, one JSON line per file)
    python3 -I commons_search.py OUTDIR --thumbs   # 1280 px thumbnails of the screened candidates

Geosearch (10 km circles along the valley floor from the standpoint to Draper), then
imageinfo + extmetadata per file; kept: taken June to August 2015 or later (AERONET
NEON_ONAQ record), 10:00 to 18:59 local, AERONET ONAQ daily AOD550 <= 0.05 that day.
Generic client name, no contact details (Commons asks for them; we send none). One request
every 3 s, backing off on HTTP 429; every response is appended to OUTDIR/meta.jsonl as it arrives.
"""
import csv
import json
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

UA = "SimulateTheWorld-research/0.1 (evaluation-only reference photos; no bulk)"
API = "https://commons.wikimedia.org/w/api.php"
CENTERS = [(40.70, -111.86), (40.66, -111.87), (40.62, -111.88), (40.58, -111.89), (40.54, -111.89), (40.66, -111.93), (40.58, -111.95)]
D = Path("/data/stw/refs/valley-view")


def get(params):
    q = urllib.parse.urlencode(dict(params, format="json"))
    req = urllib.request.Request(f"{API}?{q}", headers={"User-Agent": UA})
    for attempt in range(6):
        time.sleep(3.0)
        try:
            with urllib.request.urlopen(req, timeout=60) as r:
                return json.loads(r.read())
        except urllib.error.HTTPError as e:
            if e.code != 429:
                raise
            wait = int(e.headers.get("Retry-After") or 60)
            print("429, waiting", wait, flush=True)
            time.sleep(wait)
    raise RuntimeError("Commons kept answering 429")


def onaq():
    r = list(csv.reader(open(D / "aeronet_NEON_ONAQ_daily_l2.csv")))
    i = next(k for k, x in enumerate(r) if len(x) > 1 and x[1].startswith("Date("))
    h = r[i]
    a5, al = h.index("AOD_500nm"), h.index("440-870_Angstrom_Exponent")
    out = {}
    for x in r[i + 1:]:
        a, e = float(x[a5]), float(x[al])
        if a > 0 and e > -50:
            d, m, y = x[1].split(":")
            out[f"{y}-{m}-{d}"] = a * (550 / 500) ** -e
    return out


def meta(out):
    f = out / "meta.jsonl"
    done = {json.loads(l)["title"] for l in f.open()} if f.exists() else set()
    titles = set()
    for lat, lon in CENTERS:
        g = get({"action": "query", "list": "geosearch", "gscoord": f"{lat}|{lon}", "gsradius": 10000, "gsnamespace": 6, "gslimit": 500})
        titles |= {x["title"] for x in g["query"]["geosearch"]}
    todo = sorted(t for t in titles if t not in done and t.lower().endswith((".jpg", ".jpeg")))
    print(len(titles), "files,", len(todo), "to fetch", flush=True)
    for i in range(0, len(todo), 50):
        r = get({"action": "query", "titles": "|".join(todo[i:i + 50]), "prop": "imageinfo|coordinates",
                 "iiprop": "url|size|extmetadata|commonmetadata", "iiurlwidth": 1280, "coprop": "type|dim"})
        with f.open("a") as w:
            for p in r["query"]["pages"].values():
                w.write(json.dumps(p) + "\n")
        print(i + 50, flush=True)


def screen(out):
    aod = onaq()
    keep = []
    for l in (out / "meta.jsonl").open():
        p = json.loads(l)
        ii = (p.get("imageinfo") or [{}])[0]
        em = ii.get("extmetadata", {})
        mt = re.search(r"(\d{4})[-:](\d{2})[-:](\d{2})[ T](\d{2}):(\d{2})", em.get("DateTimeOriginal", {}).get("value", ""))
        if not mt:
            continue
        y, m, hh = int(mt[1]), int(mt[2]), int(mt[4])
        day = f"{mt[1]}-{mt[2]}-{mt[3]}"
        dt = f"{day} {mt[4]}:{mt[5]}"
        if y < 2015 or m not in (6, 7, 8) or not 10 <= hh <= 18 or day not in aod or aod[day] > 0.05:
            continue
        keep.append({"title": p["title"], "datetime": dt, "aod550_onaq": round(aod[day], 4), "thumb": ii.get("thumburl"),
                     "page": ii.get("descriptionurl"), "licence": em.get("LicenseShortName", {}).get("value"),
                     "author": em.get("Artist", {}).get("value", "")[:120], "coords": p.get("coordinates")})
    (out / "screened.json").write_text(json.dumps(keep, indent=1))
    print(len(keep), "screened")
    return keep


def thumbs(out):
    keep = json.loads((out / "screened.json").read_text())
    (out / "thumbs").mkdir(exist_ok=True)
    for k, c in enumerate(keep):
        dst = out / "thumbs" / f"c{k:03d}.jpg"
        if dst.exists() or not c["thumb"]:
            continue
        req = urllib.request.Request(c["thumb"], headers={"User-Agent": UA})
        time.sleep(1.5)
        try:
            with urllib.request.urlopen(req, timeout=60) as r:
                dst.write_bytes(r.read())
        except Exception as e:  # keep going; note it
            print("fail", c["title"], e, flush=True)


if __name__ == "__main__":
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    if "--thumbs" in sys.argv:
        thumbs(out)
    else:
        meta(out)
        screen(out)
