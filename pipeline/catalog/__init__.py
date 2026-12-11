"""Catalog stage: one STAC item per source file or collection (JSON in pipeline/catalog/items,
data under $STW_DATA/raw), the `open` / `research` profile gate and generated ATTRIBUTION
(pipeline/README.md, Catalog and Build profiles; task data-pipeline-0002).

Item = STAC Feature. Required in `properties`:
  title, stw:license_class (pd | cc0 | cc-by | nc | sa | unverified), stw:license (text),
  stw:license_source (URL of the document the class was read from), stw:attribution,
  stw:collected [start, end], stw:published, stw:product (dsm | dtm | geoid | landcover |
  catalog-meta | vegetation-potential | soil-survey | vegetation-plots | taxonomy | dem-ancillary), stw:hydro_flattened (bool or null for non-elevation), stw:datum (record).
Assets: either `assets` (each with href, file:size, file:checksum_sha256, stw:local_path) or
`stw:asset_manifest` for large collections (a JSONL in $STW_DATA with one row per file: name,
url, bytes, sha256; the item stores the manifest's own sha256, row count and byte total).

Datum record (`stw:datum`): horizontal_frame, horizontal_crs, coordinate_epoch (number, or
"plate-fixed" for NAD83(2011)), vertical_datum, geoid_model, pixel_registration, and
`sources`: for each of those fields the document (URL or file) it was read from. Elevation
items must pass pipeline.normalize.check_record; non-height items may use vertical_datum
"none".
"""
import hashlib
import json
from pathlib import Path

from .. import STW

ITEMS = Path(__file__).resolve().parent / "items"
LICENSE_CLASSES = ("pd", "cc0", "cc-by", "nc", "sa", "unverified")
OPEN_CLASSES = ("pd", "cc0", "cc-by")
PROFILES = ("open", "research")
PRODUCTS = ("dsm", "dtm", "geoid", "landcover", "catalog-meta",
            # ecology-0003: potential vegetation, soil survey, plots, taxonomy, DEM used only for statistics
            "vegetation-potential", "soil-survey", "vegetation-plots", "taxonomy", "dem-ancillary",
            # terrain-0011: satellite surface reflectance (land albedo)
            "surface-reflectance")
DATUM_FIELDS = ("horizontal_frame", "horizontal_crs", "coordinate_epoch", "vertical_datum",
                "geoid_model", "pixel_registration")


class CatalogError(ValueError):
    pass


class ProfileError(CatalogError):
    pass


def local(path):
    return Path(str(path).replace("$STW_DATA", str(STW)))


class Item:
    def __init__(self, doc, path=None):
        self.doc, self.path = doc, path
        self.id = doc["id"]
        self.p = doc.get("properties", {})

    @property
    def license_class(self):
        return self.p.get("stw:license_class")

    @property
    def datum(self):
        return self.p.get("stw:datum")

    def assets(self):
        """[(name, url, bytes, sha256, local path)] for every file of the item."""
        out = []
        for name, a in self.doc.get("assets", {}).items():
            out.append((name, a.get("href"), a.get("file:size"), a.get("file:checksum_sha256"),
                        a.get("stw:local_path")))
        m = self.p.get("stw:asset_manifest")
        if m:
            mp = local(m["path"])
            for line in mp.read_text().splitlines():
                if line.strip():
                    r = json.loads(line)
                    out.append((r["name"], r["url"], r["bytes"], r["sha256"],
                                str(Path(m["path"]).parent / m.get("subdir", "") / r["name"])))
        return out

    def checksum_digest(self):
        """sha256 over the item JSON and all asset checksums (the build cache key part)."""
        h = hashlib.sha256(json.dumps(self.doc, sort_keys=True).encode())
        m = self.p.get("stw:asset_manifest")
        if m:
            h.update(m["sha256"].encode())
        return h.hexdigest()

    def manifest_record(self):
        rec = {"id": self.id, "title": self.p.get("title"), "license_class": self.license_class,
               "attribution": self.p.get("stw:attribution"), "datum": self.datum,
               "item_sha256": self.checksum_digest()}
        m = self.p.get("stw:asset_manifest")
        if m:
            rec["asset_manifest"] = {k: m[k] for k in ("path", "sha256", "count", "bytes")}
        else:
            rec["assets"] = [{"name": a[0], "sha256": a[3], "bytes": a[2]} for a in self.assets()]
        return rec


def load(item_id=None):
    items = {}
    for p in sorted(ITEMS.glob("*.json")):
        doc = json.loads(p.read_text())
        items[doc["id"]] = Item(doc, p)
    if item_id is None:
        return items
    if item_id not in items:
        raise CatalogError(f"no catalog item {item_id!r}")
    return items[item_id]


def problems(item, check_files=False):
    """List of completeness problems for one item (empty = complete)."""
    p, out = item.p, []
    for k in ("title", "stw:license", "stw:license_source", "stw:attribution", "stw:published"):
        if not p.get(k):
            out.append(f"missing {k}")
    if p.get("stw:license_class") not in LICENSE_CLASSES:
        out.append(f"bad license class {p.get('stw:license_class')!r}")
    c = p.get("stw:collected")
    if not (isinstance(c, list) and len(c) == 2 and all(c)):
        out.append("missing stw:collected [start, end]")
    if p.get("stw:product") not in PRODUCTS:
        out.append(f"bad stw:product {p.get('stw:product')!r}")
    if "stw:hydro_flattened" not in p:
        out.append("missing stw:hydro_flattened")
    d = p.get("stw:datum")
    if not isinstance(d, dict):
        out.append("missing stw:datum")
    else:
        for k in DATUM_FIELDS:
            if d.get(k) in (None, ""):
                out.append(f"datum missing {k}")
            elif k != "coordinate_epoch" and not d.get("sources", {}).get(k):
                out.append(f"datum field {k} has no source document")
        if p.get("stw:product") in ("dsm", "dtm"):
            from ..normalize import check_record, DatumError
            try:
                check_record(d)
            except DatumError as e:
                out.append(f"datum record rejected by normalize: {e}")
    m = p.get("stw:asset_manifest")
    if m:
        for k in ("path", "sha256", "count", "bytes"):
            if k not in m:
                out.append(f"asset manifest missing {k}")
        mp = local(m.get("path", ""))
        if check_files:
            if not mp.exists():
                out.append(f"asset manifest {mp} missing")
            elif hashlib.sha256(mp.read_bytes()).hexdigest() != m.get("sha256"):
                out.append("asset manifest sha256 mismatch")
    try:
        assets = item.assets()
    except OSError as e:
        assets = []
        out.append(f"cannot read assets: {e}")
    if not assets:
        out.append("no assets")
    for name, url, size, sha, lp in assets:
        if not url or not isinstance(size, int) or not sha or len(sha) != 64:
            out.append(f"asset {name}: url, bytes and sha256 required")
        if check_files and lp and not m:
            f = local(lp)
            if not f.exists():
                out.append(f"asset {name}: {f} missing")
            elif f.stat().st_size != size:
                out.append(f"asset {name}: size {f.stat().st_size} != {size}")
    return out


def completeness(items=None, check_files=False):
    """pipeline/catalog_complete: fraction of items with no problems, and the problems."""
    items = load() if items is None else items
    probs = {i: problems(it, check_files) for i, it in items.items()}
    n_ok = sum(1 for v in probs.values() if not v)
    return (n_ok / len(items) if items else 0.0), {k: v for k, v in probs.items() if v}


def gate(items, profile):
    """Fail closed: profile `open` refuses any nc, sa or unverified item, naming it."""
    if profile not in PROFILES:
        raise ProfileError(f"unknown profile {profile!r}")
    bad = [f"{it.id} ({it.license_class})" for it in items
           if it.license_class not in LICENSE_CLASSES
           or (profile == "open" and it.license_class not in OPEN_CLASSES)]
    if bad:
        raise ProfileError(f"profile {profile!r} cannot read: {', '.join(bad)}")
    for it in items:
        pr = problems(it)
        if pr:
            raise CatalogError(f"catalog item {it.id} incomplete: {pr}")
    return items


def attribution(items):
    lines = ["Simulate the World build data attribution (generated from pipeline/catalog).", ""]
    for it in sorted(items, key=lambda x: x.id):
        lines.append(f"- {it.p.get('title')} [{it.license_class}]")
        lines.append(f"  {it.p.get('stw:attribution')}")
        if it.p.get("stw:attribution_notice"):
            lines.append(f"  {it.p['stw:attribution_notice']}")
        lines.append(f"  License: {it.p.get('stw:license')} ({it.p.get('stw:license_source')})")
    return "\n".join(lines) + "\n"


def manifest_item_from_jsonl(path):
    """(sha256, count, bytes) of an asset manifest JSONL, for writing into an item."""
    b = Path(path).read_bytes()
    rows = [json.loads(x) for x in b.decode().splitlines() if x.strip()]
    return hashlib.sha256(b).hexdigest(), len(rows), sum(r["bytes"] for r in rows)
