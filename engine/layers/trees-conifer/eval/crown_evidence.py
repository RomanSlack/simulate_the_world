"""Lower-crown evidence from published crown measurements (trees-conifer-0013).

    python crown_evidence.py <crownprofile.jsonl> [more.jsonl ...] [--json out.json]

Input: `conifer-eval crownprofile` output (per tree: 95th percentile and max horizontal
distance of foliated shoot ends from the stem axis per 0.25 m height bin, and foliated
shoot length per bin). Compares each tree with the published references in
eval/references-tc0013.json:

1. Crown profile (Ferrarese, Affleck and Seielstad 2015, Silva Fennica 49(1) 1106,
   terrestrial lidar, 27 Abies lasiocarpa): same method as the paper. Crown base LBH =
   lowest bin whose 95th percentile radius reaches half its maximum; z = height above
   LBH / crown length, x = radius / crown length; distance to the paper's 3-parameter
   beta curve as mean absolute error (MAE). The paper's leave-one-tree-out MAE for its
   own A. lasiocarpa trees is 0.022: a real tree misses the composite curve by that much.
   Score s = 100 / (1 + d), d = max(0, MAE - 0.022) / 0.022 (0 when the simulated tree
   is as close to the curve as real trees are). Reported for the whole crown and for the
   lower third (z < 1/3). CAVEAT: the paper's trees are stand-grown (basal area 9 to
   69 m^2/ha), so their crowns are narrower per metre of crown length (max radius 0.101 CL)
   than open-grown ones; absolute-unit scores therefore penalise open growth.
   Shape score (primary): both profiles divided by their own maximum, compared by
   crown-length decile; d = mean |sim - beta| / spread, spread = 1.4826 MAD of the whole
   clean AF crown photos' own normalised width profiles (refstats, floor 0.02), as in
   score.py; reported for all deciles and for the lower 0 to 0.4 (gap_lower's bins).
   Also against the median shape of those photos instead of the beta curve
   (`score_shape_photos`, trees-conifer-0014): the photos' own median scores 63 against
   the beta curve (decile 0.5 to 0.6: photos 0.63, beta 0.76, spread 0.04), so the two
   references disagree in the upper crown and agree in the lower 0 to 0.4.
2. Vertical foliage density (Brown 1978, USDA FS INT-197, p. 27): live-crown bulk density
   of the top crown section is 2.0 x that of the middle and bottom sections for the AF and
   whitebark pine group. Diagnostic only, not scored: Brown's mass includes branchwood,
   his section boundary is set by eye, and his trees are stand-grown dominants.
3. Maximum crown width vs open-grown and stand-grown crown width equations at each tree's
   DBH and height (diagnostic).

Evaluation only; nothing here feeds growth.
"""

import json
import math
import os
import sys

import numpy as np

# Ferrarese et al. 2015, table 2 (A. lasiocarpa, 95th width percentile, beta).
BETA_A, BETA_B, BETA_C = 1.1250, 1.6973, 0.0718
MAE_REAL = 0.022  # table 4, leave-one-tree-out cross validation, A. lasiocarpa
BROWN_RATIO = 2.0  # Brown 1978 p. 27, AF + WBP group; species within 10% of the group


def beta_x(z):
    bfn = math.gamma(BETA_A) * math.gamma(BETA_B) / math.gamma(BETA_A + BETA_B)
    z = np.clip(np.asarray(z, dtype=np.float64), 1e-9, 1 - 1e-9)
    return BETA_C * z ** (BETA_A - 1) * (1 - z) ** (BETA_B - 1) / bfn


def profile(t):
    """Ferrarese crown-length normalised points (z, x) of one tree, plus bookkeeping."""
    dz = t["bin_m"]
    r = np.array(t["r95_m"])
    h = (np.arange(len(r)) + 0.5) * dz
    top = int(np.nonzero(r > 0)[0].max())
    rmax = r.max()
    lbh_i = int(np.nonzero(r >= rmax / 2)[0].min())
    lbh = lbh_i * dz  # bottom edge of the crown-base bin
    ztop = (top + 1) * dz
    cl = ztop - lbh
    sel = slice(lbh_i, top + 1)
    z = (h[sel] - lbh) / cl
    x = r[sel] / cl
    return {"z": z, "x": x, "cl": cl, "lbh": lbh, "rmax": rmax, "z_rmax": float((h[int(np.argmax(r))] - lbh) / cl), "h": t["height_m"]}


def density_ratio(t, top_frac):
    """Foliated shoot length per envelope volume, top section / rest, over the live crown
    from LBH; envelope = stacked cylinders of the 95th percentile radius per bin."""
    p = profile(t)
    dz = t["bin_m"]
    r = np.array(t["r95_m"])
    L = np.array(t["shoot_len_m"])
    h = (np.arange(len(r)) + 0.5) * dz
    live = (h >= p["lbh"]) & (r > 0)
    vol = math.pi * r**2 * dz
    rel = (h - p["lbh"]) / p["cl"]
    topm = live & (rel >= 1 - top_frac)
    low = live & (rel < 1 - top_frac)
    return float((L[topm].sum() / vol[topm].sum()) / (L[low].sum() / vol[low].sum()))


def crown_widths(dbh_cm, h_m):
    """Published maximum crown width (m) at this DBH and height, crown ratio 1.0."""
    d = dbh_cm / 2.54
    hf = h_m / 0.3048
    ccf = 0.03 + 0.0216 * d + 0.00405 * d * d if d >= 1.0 else 0.011402 * d**1.7560  # % of an acre
    ocw = 2 * math.sqrt(ccf / 100 * 43560 / math.pi) * 0.3048
    moeur = math.exp(1.74558 + 1.08137 * math.log(d) - 0.73972 * math.log(hf) + 0.29786 * math.log(hf)) * 0.3048
    crook03 = 1.02886 * math.exp(1.01255 + 0.30374 * math.log(hf) + 0.37093 * math.log(d) - 0.13731 * math.log(hf)) * 0.3048
    bechtold = (3.9629 + 0.6469 * d) * 0.3048
    return {"wykoff1982_ccf_open": ocw, "moeur1981": moeur, "crookston2003": crook03, "bechtold2004": bechtold}


def photo_shapes(path):
    """Width profiles of the whole clean AF crowns in a refstats file, each divided by its
    maximum; returns (shapes, 1.4826 MAD per decile floored at 0.02)."""
    rows = [r for r in json.loads(open(path).read()) if r["species"] == "Abies lasiocarpa" and r["crown_wh"] is not None]
    w = np.array([np.array(r["width_profile"]) / max(r["width_profile"]) for r in rows])
    med = np.median(w, axis=0)
    return w, np.maximum(1.4826 * np.median(np.abs(w - med), axis=0), 0.02), [r["file"] for r in rows]


def main():
    global SHAPE_SPREAD, PHOTO_MEDIAN
    files = [a for a in sys.argv[1:] if a.endswith(".jsonl")]
    refstats = sys.argv[sys.argv.index("--refstats") + 1] if "--refstats" in sys.argv else os.path.join(os.environ.get("STW_DATA", "/data/stw"), "bench/refs/heldout/trees-conifer/refstats-tc0012.json")
    shapes, SHAPE_SPREAD, names = photo_shapes(refstats)
    PHOTO_MEDIAN = np.median(shapes, axis=0)
    print(f"photo shapes ({len(names)} whole clean AF crowns: {', '.join(names)}), median by decile {np.round(np.median(shapes, axis=0), 3).tolist()}")
    out = sys.argv[sys.argv.index("--json") + 1] if "--json" in sys.argv else None
    res = {}
    for f in files:
        trees = [json.loads(l) for l in open(f) if l.strip()]
        rows = []
        zs, xs = [], []
        for t in trees:
            p = profile(t)
            e = np.abs(p["x"] - beta_x(p["z"]))
            lo = p["z"] < 1 / 3
            w = crown_widths(t["dbh_cm"], t["height_m"])
            rows.append({
                "address": t["address"], "height_m": t["height_m"], "dbh_cm": t["dbh_cm"],
                "lbh_over_h": round(p["lbh"] / t["height_m"], 3), "z_widest": round(p["z_rmax"], 3),
                "rmax_over_cl": round(p["rmax"] / p["cl"], 4),
                "mae": round(float(e.mean()), 4), "mae_lower": round(float(e[lo].mean()), 4),
                "bias_lower": round(float((p["x"] - beta_x(p["z"]))[lo].mean()), 4),
                "density_top_third": round(density_ratio(t, 1 / 3), 2), "density_top_half": round(density_ratio(t, 1 / 2), 2),
                "width95_m": round(2 * t["crown_radius95_m"], 2),
                "width_over": {k: round(2 * t["crown_radius95_m"] / v, 3) for k, v in w.items()},
            })
            zs.append(p["z"])
            xs.append(p["x"])
        z = np.concatenate(zs)
        x = np.concatenate(xs)
        e = np.abs(x - beta_x(z))
        lo = z < 1 / 3
        mae, mae_lo = float(e.mean()), float(e[lo].mean())
        # composite by z decile, sim vs beta
        dec = [(round(float(np.mean(x[(z >= k / 10) & (z < (k + 1) / 10)])), 4), round(float(beta_x((k + 0.5) / 10)), 4)) for k in range(10)]
        # shape alone: each profile divided by its own maximum (absolute width aside)
        sim_d = np.array([d[0] for d in dec])
        ref_d = np.array([d[1] for d in dec])
        shape = (sim_d / sim_d.max(), ref_d / ref_d.max())

        def s(m):
            return round(100 / (1 + max(0.0, m - MAE_REAL) / MAE_REAL), 1)

        # shape score: d = mean over deciles of |sim - beta| / spread, spread = 1.4826 MAD of
        # the whole-clean-crown photos' own shapes (floor 0.02), score.py's convention
        d_shape = np.abs(shape[0] - shape[1]) / SHAPE_SPREAD
        shape_score = round(100 / (1 + float(d_shape.mean())), 1)
        shape_score_lower = round(100 / (1 + float(d_shape[:4].mean())), 1)
        d_photo = np.abs(shape[0] - PHOTO_MEDIAN) / SHAPE_SPREAD
        shape_score_photos = round(100 / (1 + float(d_photo.mean())), 1)
        shape_score_photos_lower = round(100 / (1 + float(d_photo[:4].mean())), 1)

        res[f] = {
            "n_trees": len(trees),
            "mae_all": round(mae, 4), "mae_lower_third": round(mae_lo, 4),
            "bias_lower_third": round(float((x - beta_x(z))[lo].mean()), 4),
            "score_profile": s(mae), "score_profile_lower": s(mae_lo),
            "x_by_z_decile_sim_vs_beta": dec,
            "shape_by_z_decile_sim": np.round(shape[0], 3).tolist(),
            "shape_by_z_decile_beta": np.round(shape[1], 3).tolist(),
            "shape_spread_photos": np.round(SHAPE_SPREAD, 3).tolist(),
            "score_shape": shape_score, "score_shape_lower_0_4": shape_score_lower,
            "score_shape_photos": shape_score_photos, "score_shape_photos_lower_0_4": shape_score_photos_lower,
            "z_widest_median": float(np.median([r["z_widest"] for r in rows])),
            "rmax_over_cl_median": float(np.median([r["rmax_over_cl"] for r in rows])),
            "density_ratio_top_third_median": float(np.median([r["density_top_third"] for r in rows])),
            "density_ratio_top_half_median": float(np.median([r["density_top_half"] for r in rows])),
            "brown1978_ratio": BROWN_RATIO,
            "trees": rows,
        }
        r = res[f]
        print(f"{f}: {len(trees)} trees, profile MAE {mae:.4f} (real AF trees {MAE_REAL}), lower third {mae_lo:.4f}, bias lower {r['bias_lower_third']:+.4f}, score {r['score_profile']} / lower {r['score_profile_lower']}")
        print("   x by z decile (sim, beta):", dec)
        print("   shape (x / max) by z decile, sim:", r["shape_by_z_decile_sim"], " beta:", r["shape_by_z_decile_beta"])
        print(f"   shape score {shape_score} (lower 0-0.4: {shape_score_lower}); photo shape spread {np.round(SHAPE_SPREAD, 3).tolist()}")
        print(f"   shape score against the photos' median {shape_score_photos} (lower 0-0.4: {shape_score_photos_lower})")
        print(f"   widest at z (median) {r['z_widest_median']:.3f} (beta 0.152); max radius / crown length {r['rmax_over_cl_median']:.3f} (beta 0.101)")
        print(f"   density top/rest: top third {r['density_ratio_top_third_median']:.2f}, top half {r['density_ratio_top_half_median']:.2f} (Brown 1978: {BROWN_RATIO})")
        for row in rows:
            print("  ", row)
    if out:
        with open(out, "w") as fh:
            json.dump(res, fh, indent=1)


if __name__ == "__main__":
    main()
