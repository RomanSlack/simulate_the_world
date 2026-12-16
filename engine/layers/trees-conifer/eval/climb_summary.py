"""One-line summary of a measure tag for the trees-conifer-0014 climb:
    python climb_summary.py <tag>
Reads score.json (S5c refs, tune and held out), crown_evidence.json and arch.json from the
measure directory. Evaluation only."""

import json
import os
import sys
from pathlib import Path

tag = sys.argv[1]
d = Path(os.environ.get("TC_MEASURE", Path(os.environ.get("STW_DATA", "/data/stw")) / "trees-conifer" / "measure")) / tag
sc = json.loads((d / "score.json").read_text())
ce = list(json.loads((d / "crown_evidence.json").read_text()).values())[0]
a = json.loads((d / "arch.json").read_text())
m = sc["tune"]["metrics"]
out = {
    "tag": tag,
    "cfg": sc["cfg"],
    "score_tune": sc["tune"]["score"],
    "score_holdout": sc["holdout"]["score"],
    "groups_tune": sc["tune"]["groups"],
    "groups_holdout": sc["holdout"]["groups"],
    "gaps_lower_mid_upper": [m[k]["value"] for k in ("gap_lower", "gap_mid", "gap_upper")],
    "width_profile": m["width_profile"]["value"],
    "width_profile_tune_ref": m["width_profile"]["ref_median"],
    "crown_wh": m["crown_wh"]["value"],
    "centroid": m["area_centroid_rel"]["value"],
    "arch": {k: v["value"] for k, v in sc["arch"].items()},
    "score_shape": ce["score_shape"],
    "score_shape_lower_0_4": ce["score_shape_lower_0_4"],
    "score_shape_photos": ce["score_shape_photos"],
    "score_shape_photos_lower_0_4": ce["score_shape_photos_lower_0_4"],
    "profile_mae": ce["mae_all"],
    "profile_mae_lower": ce["mae_lower_third"],
    "shape_sim": ce["shape_by_z_decile_sim"],
    "z_widest": ce["z_widest_median"],
    "rmax_over_cl": ce["rmax_over_cl_median"],
    "density_top_third_over_rest": ce["density_ratio_top_third_median"],
    "density_top_half_over_rest": ce["density_ratio_top_half_median"],
    "grow_s_median": sorted(a["grow_s"])[len(a["grow_s"]) // 2],
    "hash_t0": a["hashes"][0],
}
print(json.dumps(out))
