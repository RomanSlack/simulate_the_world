"""Parse LANDFIRE BpS description documents (CONUS-HI, Jan 2023 release, docx) into per-model
succession classes: reference percent, upper-layer lifeform, cover and height ranges (from the
document's own succession-class mapping-rules grid), stand age range (from the deterministic
transitions table), maximum tree size class, and indicator species per class.
"""
import io
import re
import zipfile

import docx
from docx.table import Table
from docx.text.paragraph import Paragraph

from common import RAW

ZIP = RAW / "landfire" / "models" / "bps_descriptions_conus_hi_jan2023.zip"
_Z = None


def _zip():
    global _Z
    if _Z is None:
        _Z = zipfile.ZipFile(ZIP)
    return _Z


def _blocks(d):
    for el in d.element.body.iterchildren():
        tag = el.tag.split("}")[1]
        if tag == "p":
            yield Paragraph(el, d)
        elif tag == "tbl":
            yield Table(el, d)


def _rows(t):
    return [[c.text.strip() for c in r.cells] for r in t.rows]


def _range(s):
    """'0-0.5' -> (0, 0.5); '>1.0' -> (1.0, None); '41 - 50' -> (41, 50)."""
    s = s.replace(" ", "")
    if s.startswith(">"):
        return float(s[1:]), None
    a, b = s.split("-")
    return float(a), float(b)


def parse(model_code):
    name = f"LANDFIRE_CONUS-HI_BpS_Descriptions_Jan2023/{model_code}.docx"
    d = docx.Document(io.BytesIO(_zip().read(name)))
    out = {"model_code": model_code, "classes": {}, "dominant_species": [], "rules": [], "transitions": []}
    cur = None
    section = None
    for b in _blocks(d):
        if isinstance(b, Paragraph):
            t = b.text.strip()
            if not t:
                continue
            m = re.match(r"^Class ([A-E])\s+(\d+(?:\.\d+)?)\s+(.+)$", t)
            if m:
                cur = m.group(1)
                out["classes"][cur] = {"ref_pct_doc": float(m.group(2)), "label": m.group(3).strip(),
                                       "indicators": [], "description": "", "max_tree_size": ""}
                section = "class"
                continue
            if t.startswith("Maximum Tree Size Class") and cur:
                out["classes"][cur]["max_tree_size"] = t[len("Maximum Tree Size Class"):].strip()
                continue
            if t in ("Model Parameters", "References"):
                cur, section = None, t
                continue
            if t == "BpS Dominant and Indicator Species":
                section = "dominant"
                continue
            if t == "Vegetation Description":
                section = "vegdesc"
                continue
            if section == "vegdesc" and not out.get("vegetation_description"):
                out["vegetation_description"] = t
            if cur and t not in ("Indicator Species", "Description") and section == "class":
                c = out["classes"][cur]
                if not c["description"]:
                    c["description"] = t
        else:
            rows = _rows(b)
            if not rows:
                continue
            h = rows[0]
            if h[:4] == ["Symbol", "Scientific Name", "Common Name", "Canopy Position"] and cur:
                out["classes"][cur]["indicators"] = [(r[0], r[1], r[3]) for r in rows[1:] if r[0]]
            elif h[:3] == ["Symbol", "Scientific Name", "Common Name"] and section == "dominant":
                out["dominant_species"] = [(r[0], r[1], r[2]) for r in rows[1:] if r[0]]
            elif h and h[0] == "Upper Layer Lifeform" and len(rows) > 2:
                bins = [_range(x) for x in rows[1][2:]]
                for r in rows[2:]:
                    if not r[0] or not r[1]:
                        continue
                    hb = _range(r[1])
                    for cb, cls in zip(bins, r[2:]):
                        out["rules"].append((r[0], hb, cb, cls))
            elif h[:2] == ["From Class", "Begins at (yr)"]:
                for r in rows[1:]:
                    if r[0]:
                        out["transitions"].append((r[0], int(float(r[1])), r[2], int(float(r[3]))))
    # cover and height per class from the mapping-rules grid
    for letter, c in out["classes"].items():
        cells = [(lf, hb, cb, cls) for lf, hb, cb, cls in out["rules"] if cls[:1] == letter]
        if not cells:
            continue
        lfs = sorted({x[0] for x in cells})
        c["upper_lifeform"] = "/".join(lfs)
        c["leaf_form"] = "/".join(sorted({x[3][1:].strip() for x in cells if len(x[3]) > 1}))
        c["cover_min"] = min(x[2][0] for x in cells)
        c["cover_max"] = max(x[2][1] for x in cells)
        lo = min(x[1][0] for x in cells)
        his = [x[1][1] for x in cells]
        c["height_min_m"] = lo
        c["height_max_m"] = None if any(v is None for v in his) else max(his)
    # ages: match each class to its deterministic-transition row by label (Early1:OPN <->
    # "Early Development 1 - Open"); fall back to table order only when labels do not resolve
    letters = sorted(out["classes"])
    used = set()
    for i, letter in enumerate(letters):
        c = out["classes"][letter]
        k = _label_key(c["label"])
        cand = [j for j, tr in enumerate(out["transitions"]) if _label_key(tr[0]) == k and j not in used]
        match = bool(cand)
        j = cand[0] if cand else (i if i < len(out["transitions"]) and i not in used else None)
        if j is None:
            continue
        used.add(j)
        tr = out["transitions"][j]
        c["age_label"] = tr[0]
        c["age_start_yr"] = tr[1]
        c["age_end_yr"] = tr[3]
        c["age_label_match"] = match
    return out


def _label_key(s):
    """'Mid Development 2 - Closed' and 'Mid2:CLS' -> ('mid', '2', 'cls')."""
    s = s.lower()
    stage = next((k for k in ("early", "mid", "late") if k in s), "?")
    num = re.search(r"(\d)", s)
    struct = "all" if "all" in s else ("opn" if ("open" in s or "opn" in s) else ("cls" if ("clos" in s or "cls" in s) else "?"))
    return stage, num.group(1) if num else "?", struct


if __name__ == "__main__":
    import json
    import sys
    print(json.dumps(parse(sys.argv[1]), indent=1, default=str)[:6000])
