"""Shared paths and a save-as-you-go downloader for the ecology-0003 data build.

Everything lands under $STW_DATA (default /data/stw), never in git. Each finished download is
appended to $STW_DATA/raw/ecology/manifest.jsonl (url, path, bytes, sha256, time) the moment it
completes; reruns skip files that are already recorded and present.
"""
import hashlib
import json
import os
import time
from pathlib import Path

import requests

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
RAW = STW / "raw"
ECO_RAW = RAW / "ecology"
DERIVED = STW / "derived" / "ecology"
MANIFEST = ECO_RAW / "manifest.jsonl"
REPO = Path(__file__).resolve().parents[3]
TABLES = REPO / "layers" / "ecology" / "data"

# Dive area of interest (WGS84 lon/lat): Salt Lake Valley from the Great Salt Lake south shore to
# the Traverse Range, Oquirrh crest on the west, Wasatch crest past Twin Peaks and Brighton on
# the east. About 59 km x 48 km = 2,830 km^2.
AOI = (-112.25, 40.42, -111.55, 40.85)

UA = {"User-Agent": "stw-pipeline/0.1 (open-data research client)"}


def sha256(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return h.hexdigest()


def _recorded():
    out = {}
    if MANIFEST.exists():
        for line in MANIFEST.read_text().splitlines():
            if line.strip():
                r = json.loads(line)
                out[r["path"]] = r
    return out


def record(url, path, **extra):
    path = Path(path)
    r = {"url": url, "path": str(path).replace(str(STW), "$STW_DATA"), "bytes": path.stat().st_size,
         "sha256": sha256(path), "fetched": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())}
    r.update(extra)
    MANIFEST.parent.mkdir(parents=True, exist_ok=True)
    with open(MANIFEST, "a") as f:
        f.write(json.dumps(r) + "\n")
    return r


def fetch(url, dest, method="GET", data=None, timeout=300, **extra):
    """Download url to dest unless already recorded. Writes dest.part, renames on success."""
    dest = Path(dest)
    key = str(dest).replace(str(STW), "$STW_DATA")
    rec = _recorded().get(key)
    if rec and dest.exists():
        return rec
    dest.parent.mkdir(parents=True, exist_ok=True)
    tmp = dest.with_name(dest.name + ".part")
    for attempt in range(4):
        try:
            with requests.request(method, url, data=data, headers=UA, stream=True, timeout=timeout) as r:
                r.raise_for_status()
                if "text/html" in r.headers.get("content-type", "") and dest.suffix not in (".html", ".htm"):
                    raise ValueError(f"{url} answered with an HTML page, not data")
                with open(tmp, "wb") as f:
                    for b in r.iter_content(1 << 20):
                        f.write(b)
            break
        except requests.RequestException:
            if attempt == 3:
                raise
            time.sleep(5 * (attempt + 1))
    os.replace(tmp, dest)
    return record(url, dest, **extra)
