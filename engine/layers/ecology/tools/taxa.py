"""Native status and growth habit for every species symbol that enters an ecology table.

Order of authority:
 1. research 03's exclusion list (always excluded, whatever any database says);
 2. USDA PLANTS PlantProfile, L48 status (cached per symbol under raw/ecology/plants/; the
    service answered 503 on 2026-12-11, so the cache may be empty);
 3. WCVP v16 (Kew, CC BY 3.0): `introduced` flag for TDWG level-3 area UTA (Utah), matched
    by scientific name (accepted name or synonym, genus + species epithet);
 4. BLM AIM `Nonnative` flag for species seen on AIM plots.
A species is kept as native if more sources say native than introduced (ties: introduced). PLANTS nativity comes from the FIA DataMart copy of the PLANTS dictionary
(REF_PLANT_DICTIONARY, US_NATIVITY) when the PLANTS service is down. Generic NRCS codes (2GP perennial grass, 2FP forb, 2SD shrub, ...) are functional
groups, kept and flagged `group`.
"""
import json
import pickle
import re
import zipfile

import pandas as pd
import requests

from common import DERIVED, ECO_RAW

# research 03 section 2 (Fauna, exclusion list), plants only; PLANTS symbols and genera
EXCLUDE_SYMBOLS = {
    "BRTE": "cheatgrass", "PHAU7": "Phragmites australis (invasive haplotype; native ssp. is PHAUA7)",
    "ELAN": "Russian olive", "TARA": "tamarisk", "TACH2": "tamarisk", "TAMAR2": "tamarisk",
    "SAKA": "Russian thistle", "SATR12": "Russian thistle", "SALSO": "Russian thistle",
    "HAGL": "halogeton", "BRIN2": "smooth brome", "POPR": "Kentucky bluegrass (contested native status)",
    "TAOF": "common dandelion",
}
EXCLUDE_NAMES = {"bromus tectorum", "elaeagnus angustifolia", "tamarix", "salsola", "halogeton glomeratus",
                 "bromus inermis", "poa pratensis", "taraxacum officinale"}
GROUP_PREFIX = "2"
PLANTS = "https://plantsservices.sc.egov.usda.gov/api/PlantProfile?symbol={}"


def binomial(name):
    if not isinstance(name, str):
        return ""
    w = re.sub(r"[^A-Za-z\- ]", " ", name).split()
    w = [x for x in w if x.lower() not in ("x", "ssp", "var", "subsp")]
    return " ".join(w[:2]).lower()


def excluded(sym, name):
    if sym in EXCLUDE_SYMBOLS:
        return EXCLUDE_SYMBOLS[sym]
    b = binomial(name)
    for n in EXCLUDE_NAMES:
        if b == n or b.split(" ")[0] == n:
            return n
    return ""


def plants_status(sym, try_network=True):
    p = ECO_RAW / "plants" / f"{sym}.json"
    if p.exists():
        d = json.loads(p.read_text())
    elif try_network:
        try:
            r = requests.get(PLANTS.format(sym), timeout=30)
        except requests.RequestException:
            return None
        if not (r.ok and r.text.lstrip().startswith("{")):
            return None
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(r.text)
        d = r.json()
    else:
        return None
    sts = [s.get("Status") for s in d.get("NativeStatuses", []) if s.get("Region") == "L48"]
    return ",".join(s for s in sts if s) or None


_WCVP = None


def wcvp():
    """{binomial: (introduced_in_UTA or None, lifeform)} for accepted names and their synonyms."""
    global _WCVP
    if _WCVP is not None:
        return _WCVP
    cache = DERIVED / "wcvp_uta.pkl"
    if cache.exists():
        _WCVP = pickle.loads(cache.read_bytes())
        return _WCVP
    z = zipfile.ZipFile(ECO_RAW / "wcvp" / "wcvp.zip")
    names = pd.read_csv(z.open("wcvp_names.csv"), sep="|", usecols=[
        "plant_name_id", "taxon_rank", "taxon_status", "genus", "species", "lifeform_description",
        "accepted_plant_name_id"], dtype=str, low_memory=False)
    names = names[names.taxon_rank.isin(["Species", "Subspecies", "Variety"]) & names.species.notna()]
    dist = pd.read_csv(z.open("wcvp_distribution.csv"), sep="|", usecols=[
        "plant_name_id", "area_code_l3", "introduced"], dtype=str)
    uta = dist[dist.area_code_l3 == "UTA"].groupby("plant_name_id").introduced.apply(
        lambda s: int(s.astype(int).min()))
    acc = names.set_index("plant_name_id")
    life = acc.lifeform_description.to_dict()
    out = {}
    for r in names.itertuples():
        a = r.accepted_plant_name_id if isinstance(r.accepted_plant_name_id, str) else r.plant_name_id
        b = f"{r.genus} {r.species}".lower()
        st = uta.get(a)
        lf = life.get(a) if isinstance(life.get(a), str) else None
        prev = out.get(b)
        # prefer an accepted record that has a Utah status
        if prev is None or (prev[0] is None and st is not None) or r.taxon_status == "Accepted":
            if prev is not None and prev[0] is not None and st is None:
                continue
            out[b] = (None if st is None else int(st), lf)
    _WCVP = out
    cache.parent.mkdir(parents=True, exist_ok=True)
    cache.write_bytes(pickle.dumps(out))
    return out


_PD = None


def plant_dictionary():
    """FIA REF_PLANT_DICTIONARY (a USDA PLANTS copy shipped by FIA DataMart, public domain):
    {symbol: (scientific name, L48 nativity, growth habit, symbol type)}; old symbols follow NEW_SYMBOL."""
    global _PD
    if _PD is not None:
        return _PD
    d = pd.read_csv(ECO_RAW / "fia" / "REF_PLANT_DICTIONARY.csv", dtype=str, usecols=[
        "SYMBOL_TYPE", "SYMBOL", "SCIENTIFIC_NAME", "NEW_SYMBOL", "US_NATIVITY", "GROWTH_HABIT"])
    cur = {r.SYMBOL: r for r in d.itertuples() if r.SYMBOL_TYPE != "Old"}
    out = {}
    for r in d.itertuples():
        t = cur.get(r.NEW_SYMBOL) if r.SYMBOL_TYPE == "Old" and isinstance(r.NEW_SYMBOL, str) else r
        t = t if t is not None else r
        m = re.search(r"L48\(([^)]*)\)", t.US_NATIVITY) if isinstance(t.US_NATIVITY, str) else None
        out[r.SYMBOL] = (t.SCIENTIFIC_NAME, m.group(1) if m else None,
                         t.GROWTH_HABIT if isinstance(t.GROWTH_HABIT, str) else None, t.SYMBOL_TYPE)
    # genus records carry no growth habit: use the most common habit of the genus's species
    gh = d[d.SYMBOL_TYPE == "Species"].assign(g=d.SCIENTIFIC_NAME.str.split(" ").str[0])
    gh = gh.dropna(subset=["GROWTH_HABIT"]).groupby("g").GROWTH_HABIT.agg(lambda x: x.str.split(",").str[0].mode().iloc[0])
    for k, v in list(out.items()):
        if v[3] == "Genus" and v[2] is None and isinstance(v[0], str):
            out[k] = (v[0], v[1], gh.get(v[0].split(" ")[0]), v[3])
    _PD = out
    return out


EXCLUDE_GENERA = {"bromus", "tamarix", "salsola", "elaeagnus", "halogeton", "taraxacum"}
AIM_UNKNOWN = re.compile(r"^(AF|AG|PF|PG|SH|SS|TR|AS|PS|SU|PU|AAFF|PPGG|PPFF)\d*$")


def classify(symbols, aim_flags, try_network=True):
    """symbols: {sym: scientific name or None}. aim_flags: {sym: 'NATIVE'|'EXOTIC'}.
    Returns DataFrame: symbol, sci_name, status (native|introduced|group|genus|unknown), reason,
    growth_habit."""
    w = wcvp()
    pd_ = plant_dictionary()
    rows = []
    net = try_network
    for sym, name in sorted(symbols.items()):
        pdr = pd_.get(sym)
        if pdr and not isinstance(name, str):
            name = pdr[0]
        habit = pdr[2] if pdr else None
        if sym.startswith(GROUP_PREFIX) or sym == "CONIFER":
            rows.append((sym, name, "group", "functional-group code", habit))
            continue
        if AIM_UNKNOWN.match(sym) and not pdr:
            rows.append((sym, name, "group", "AIM unknown-species code", habit))
            continue
        ex = excluded(sym, name)
        if ex:
            rows.append((sym, name, "introduced", "research 03 exclusion list: " + ex, habit))
            continue
        if pdr and pdr[3] == "Genus":
            g = (pdr[0] or "").lower()
            if g in EXCLUDE_GENERA:
                rows.append((sym, name, "introduced", "genus contains an excluded species (research 03)", habit))
            else:
                rows.append((sym, name, "genus", f"genus-level record, PLANTS L48 {pdr[1]}", habit))
            continue
        ps = plants_status(sym, net)
        if ps is None and net:
            net = False  # service down: do not hammer it for every symbol
        wi, lf = w.get(binomial(name), (None, None))
        af = aim_flags.get(sym)
        af = af if isinstance(af, str) else None
        intro, nat = [], []
        for label, st in (("PLANTS L48", ps), ("PLANTS (FIA dictionary) L48", pdr[1] if pdr else None)):
            if st:
                parts = [x.strip() for x in st.split(",")]
                (intro if ("I" in parts and "N" not in parts) else nat).append(f"{label} {st}")
        if wi is not None:
            (intro if wi == 1 else nat).append("WCVP UTA " + ("introduced" if wi else "native"))
        if af and af.upper() in ("EXOTIC", "NONNATIVE", "NON-NATIVE", "INTRODUCED"):
            intro.append("AIM " + af)
        elif af and af.upper() == "NATIVE":
            nat.append("AIM " + af)
        habit = habit or lf
        # sources disagree for a few taxa (e.g. the FIA copy of PLANTS lists Artemisia ludoviciana
        # as L48 introduced; WCVP and AIM say native): majority wins, ties count as introduced
        if intro and len(intro) >= len(nat):
            rows.append((sym, name, "introduced", "; ".join(intro + nat), habit))
        elif nat:
            rows.append((sym, name, "native", "; ".join(nat), habit))
        else:
            rows.append((sym, name, "unknown", "no source", habit))
    return pd.DataFrame(rows, columns=["symbol", "sci_name", "status", "reason", "growth_habit"])
