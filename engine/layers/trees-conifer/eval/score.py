"""Tree realism score (spike S5b/S5c method; layer copy for trees-conifer-0002).

    python score.py score <tag> [--log "hypothesis" --verdict kept|reverted --baseline <tag>]

Renders and arch.json come from `conifer-eval measure <tag>` under $TC_MEASURE (default
$STW_DATA/trees-conifer/measure). Reference statistics are spike S5c's refstats-s5c.json
(segmented once by `spikes/s5c-crown-density/score.py refs`), or with
TC_REFSTATS=refstats-tc0010.json the extended set from `refs.py` (trees-conifer-0010;
refstats-tc0012.json adds the owner-supplied photos of trees-conifer-0012);
the photos and their statistics stay under $STW_DATA and never enter git or the gallery.
Run with /data/stw/.venv/bin/python (numpy, scipy, Pillow, scikit-image).

Score = weighted mean of per-metric scores s = 100 / (1 + d), where d >= 0 is a distance
in units of the reference's own spread:
  - architecture metrics (group A): d = 0 inside the published range, else the distance
    to the nearest bound divided by the range width (targets.json, every range sourced);
  - silhouette and gap metrics (group S) and image statistics (group I): d = |sim - median|
    / spread over the TUNE reference photos (spread = 1.4826 MAD, floored per metric).
    The HOLDOUT photos are scored the same way but never used while climbing.
Weights: A 0.4, S 0.4, I 0.2. 100 = every metric at the reference.
"""

import json
import os
import sys
from pathlib import Path

import numpy as np
from PIL import Image

import silhouette as S

HERE = Path(__file__).parent
DATA = Path(os.environ.get("STW_DATA", "/data/stw"))
OUT = Path(os.environ.get("TC_MEASURE", DATA / "trees-conifer" / "measure"))
REFDIR = DATA / "bench" / "refs" / "heldout" / "trees-conifer"
LOG = HERE.parent / "experiments.jsonl"
# Reference set: S5c's 14 photos by default; TC_REFSTATS=refstats-tc0010.json scores
# against trees-conifer-0010's extended set (`python refs.py`), written to
# score-<stem>.json so both rulers can sit side by side in one measure directory.
REFSTATS = REFDIR / os.environ.get("TC_REFSTATS", "refstats-s5c.json")
SCORE_FILE = "score.json" if REFSTATS.name == "refstats-s5c.json" else f"score-{REFSTATS.stem}.json"
TARGETS = json.loads((HERE / "targets.json").read_text())
WEIGHTS = {"A": 0.4, "S": 0.4, "I": 0.2}

S_METRICS = {  # name: (group, floor of spread)
    "crown_wh": ("S", 0.03),
    "width_profile": ("S", 0.02),
    "gap_lower": ("S", 0.04),
    "gap_mid": ("S", 0.04),
    "gap_upper": ("S", 0.04),
    "area_centroid_rel": ("S", 0.02),
    "fill_ratio": ("S", 0.04),
    "boundary_dim": ("I", 0.03),
    "spectrum_slope": ("I", 0.1),
}


def load_rgb(p):
    return np.asarray(Image.open(p).convert("RGB")).astype(np.float64) / 255.0


def ref_summary(rows, split, species=None):
    sel = [r for r in rows if r["split"] == split and (species is None or r["species"] == species)]
    out = {"n": len(sel)}
    for m, (_, floor) in S_METRICS.items():
        v = np.array([[np.nan if x is None else x for x in r[m]] if isinstance(r[m], list) else (np.nan if r[m] is None else r[m]) for r in sel], dtype=np.float64)
        out["n_" + m] = int(np.sum(np.isfinite(v).any(axis=tuple(range(1, v.ndim))) if v.ndim > 1 else np.isfinite(v)))
        med = np.nanmedian(v, axis=0)
        mad = 1.4826 * np.nanmedian(np.abs(v - med), axis=0)
        out[m] = (med, np.maximum(mad, floor))
    return out


def arch_metrics(t):
    """Architecture statistics of one measured tree (arch.json entry)."""
    b = np.array(t["branches"], dtype=np.float64).reshape(-1, 7)
    H = t["height_m"]
    m = {}
    hs = np.array(t["height_series_m"])
    inc = np.diff(np.concatenate([[0.0], hs]))
    # increments between ages 20 and the end, as a dendrochronologist would sample them
    # detrended: increment / its 9-year centred running mean (removes the age trend)
    run = np.convolve(inc, np.ones(9) / 9, mode="same")
    ratio = inc[23:-4] / np.maximum(run[23:-4], 1e-9)
    m["leader_increment_cv"] = float(ratio.std())
    rel = b[:, 1] / max(H, 1e-9)
    alive = b[:, 5] > 0
    fol = b[:, 6] > 0
    # whorls: branches grouped by birth year, live ones in the mid crown (0.4 to 0.8 of H)
    mid = (rel >= 0.4) & (rel <= 0.8) & fol
    years = np.unique(b[mid, 0])
    m["branches_per_whorl"] = float(np.mean([np.sum(b[mid, 0] == y) for y in years])) if len(years) else 0.0
    up = (rel >= 0.67) & fol
    lo = (rel < 0.33) & (rel > 0.02)
    m["branch_angle_upper_deg"] = float(np.median(b[up, 2])) if up.any() else 0.0
    m["branch_angle_lower_deg"] = float(np.median(b[lo & fol, 2])) if (lo & fol).any() else 180.0
    m["dead_branch_frac_lower"] = float(np.mean(~alive[lo])) if lo.any() else 0.0
    mid_live = (rel >= 0.33) & (rel <= 0.67) & fol
    m["branch_angle_mid_deg"] = float(np.median(b[mid_live, 2])) if mid_live.any() else 0.0
    dbh = max(t["dbh_cm"], 1e-9)
    d_in = dbh / 2.54
    h_fvs = (4.5 + np.exp(4.4717 - 6.7387 / (d_in + 1.0))) * 0.3048
    m["height_over_fvs"] = H / h_fvs
    lcw = (3.9629 + 0.6469 * d_in) * 0.3048
    m["crown_width_over_bechtold"] = 2 * t["crown_radius95_m"] / lcw
    m["tla_over_dbh2"] = t["needle_area_m2"] * 3.21 / dbh**2
    m["la_sa_m2_per_cm2"] = t["needle_area_m2"] / max(t["sapwood_cm2"], 1e-9)
    m["crown_ratio"] = (H - t["crown_base_m"]) / max(H, 1e-9)
    m["stems_at_bh"] = t["stems_at_bh"]
    return m


def d_range(v, lo, hi):
    if lo <= v <= hi:
        return 0.0
    w = max(hi - lo, 1e-9)
    return (lo - v) / w if v < lo else (v - hi) / w


def score_tag(tag):
    a = json.loads((OUT / tag / "arch.json").read_text())
    rows = json.loads(REFSTATS.read_text())
    per_tree = []
    for k, t in enumerate(a["trees"]):
        am = arch_metrics(t)
        sims = []
        for v in range(2):
            cov = np.asarray(Image.open(OUT / tag / f"t{k}-v{v}-cov.pgm"))
            sims.append(S.stats(S.render_mask(cov)))
        per_tree.append((am, sims))
    res = {"tag": tag, "cfg": a["cfg"], "grow_s": a["grow_s"], "loadavg": [a["loadavg_start"], a["loadavg_end"]]}
    # Architecture: mean over trees of each metric, compared with its range.
    arch = {}
    for name, tg in TARGETS["arch"].items():
        v = float(np.mean([am[name] for am, _ in per_tree]))
        d = d_range(v, tg["lo"], tg["hi"])
        arch[name] = {"value": round(v, 4), "lo": tg["lo"], "hi": tg["hi"], "d": round(d, 3), "s": round(100 / (1 + d), 2)}
    res["arch"] = arch
    res["diag"] = {k: round(float(np.mean([am[k] for am, _ in per_tree])), 4) for k in per_tree[0][0]}
    for split in ("tune", "holdout"):
        ref = ref_summary(rows, split)
        comp = {}
        for m, (grp, _) in S_METRICS.items():
            med, spread = ref[m]
            ds = []
            vals = []
            for _, sims in per_tree:
                for st in sims:
                    x = np.array(st[m], dtype=np.float64)
                    vals.append(x)
                    ds.append(float(np.nanmean(np.abs(x - med) / spread)))
            d = float(np.mean(ds))
            vm = np.nanmean(np.array(vals), axis=0)
            comp[m] = {
                "group": grp,
                "value": np.round(vm, 4).tolist() if np.ndim(vm) else round(float(vm), 4),
                "ref_median": np.round(med, 4).tolist() if np.ndim(med) else round(float(med), 4),
                "d": round(d, 3),
                "s": round(100 / (1 + d), 2),
            }
        groups = {"A": [v["s"] for v in arch.values()]}
        for v in comp.values():
            groups.setdefault(v["group"], []).append(v["s"])
        gs = {g: float(np.mean(x)) for g, x in groups.items()}
        total = sum(WEIGHTS[g] * gs[g] for g in WEIGHTS)
        res[split] = {"n_refs": ref["n"], "metrics": comp, "groups": {g: round(x, 2) for g, x in gs.items()}, "score": round(total, 2)}
    (OUT / tag / SCORE_FILE).write_text(json.dumps(res, indent=1))
    return res


def a_seeds(tag):
    return json.loads((OUT / tag / "arch.json").read_text())["addresses"]


def seeds_label(addrs):
    """Seed set name for the log: 1 (7-10), 2 (21-24), else the address list (climb set)."""
    if addrs == [21, 22, 23, 24]:
        return "2"
    if addrs == [7, 8, 9, 10]:
        return "1"
    return "climb16 (101-116)" if addrs == list(range(101, 117)) else ",".join(map(str, addrs))


def brief(res):
    t = res["tune"]
    return f"{res['tag']:24s} score {t['score']:6.2f} (A {t['groups']['A']:.1f} S {t['groups']['S']:.1f} I {t['groups']['I']:.1f}) holdout {res['holdout']['score']:6.2f}"


def main():
    tag = sys.argv[2]
    res = score_tag(tag)
    print(brief(res))
    for k, v in res["arch"].items():
        print(f"  A {k:26s} {v['value']:9.3f}  [{v['lo']}, {v['hi']}]  s {v['s']:.1f}")
    print("  diagnostics:", res["diag"])
    for k, v in res["tune"]["metrics"].items():
        val = v["value"] if not isinstance(v["value"], list) else "profile"
        ref = v["ref_median"] if not isinstance(v["ref_median"], list) else ""
        print(f"  {v['group']} {k:26s} {val!s:>9}  ref {ref!s:>8}  d {v['d']:.2f} s {v['s']:.1f}")
    if "--log" in sys.argv:
        hyp = sys.argv[sys.argv.index("--log") + 1]
        verdict = sys.argv[sys.argv.index("--verdict") + 1] if "--verdict" in sys.argv else ""
        base = sys.argv[sys.argv.index("--baseline") + 1] if "--baseline" in sys.argv else None
        line = {
            "tag": tag,
            "cfg": res["cfg"],
            "hypothesis": hyp,
            "score_tune": res["tune"]["score"],
            "score_holdout": res["holdout"]["score"],
            "groups_tune": res["tune"]["groups"],
            "groups_holdout": res["holdout"]["groups"],
            "gaps_lower_mid_upper": [res["tune"]["metrics"][k]["value"] for k in ("gap_lower", "gap_mid", "gap_upper")],
            "fill_ratio": res["tune"]["metrics"]["fill_ratio"]["value"],
            "arch": {k: v["value"] for k, v in res["arch"].items()},
            "seeds": seeds_label(a_seeds(tag)),
            "grow_s_median": round(float(np.median(res["grow_s"])), 3),
            "loadavg": res["loadavg"][0],
            "verdict": verdict,
            "refs": REFSTATS.name,
        }
        if base:
            b = json.loads((OUT / base / SCORE_FILE).read_text())
            line["baseline"] = base
            line["score_tune_before"] = b["tune"]["score"]
            line["delta_tune"] = round(res["tune"]["score"] - b["tune"]["score"], 2)
            line["score_holdout_before"] = b["holdout"]["score"]
            line["delta_holdout"] = round(res["holdout"]["score"] - b["holdout"]["score"], 2)
        commit = os.popen("git -C " + str(HERE) + " rev-parse --short HEAD").read().strip()
        line["commit"] = commit
        with open(LOG, "a") as f:
            f.write(json.dumps(line) + "\n")
        print("logged", line)


if __name__ == "__main__":
    main()
