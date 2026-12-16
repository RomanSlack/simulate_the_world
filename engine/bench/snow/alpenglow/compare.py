#!/usr/bin/env python3
"""Join lrt_direct.json (libRadtran) and engine_sun.json (engine CPU) into one table."""
import json
from pathlib import Path
import numpy as np
H = Path(__file__).resolve().parent
L = json.loads((H / "lrt_direct.json").read_text())
E = json.loads((H / "engine_sun.json").read_text())
M = np.linalg.inv(np.array([[3.2404542, -1.5371385, -0.4985314], [-0.9692660, 1.8760108, 0.0415560], [0.0556434, -0.2040259, 1.0572252]]))
def xy(rgb):
    X = M @ np.array(rgb); return X[0] / X.sum(), X[1] / X.sum()
eng = {(round(r["alt_km"], 1), r["el"]): r for r in E["rows"]}
lrt = {(round(r["alt_km"], 1), r["elev_deg"]): r for r in L["rows"]}
out = []
print("alt el | LRT own r/g b/g (xy) | LRT refr r/g b/g | ENG same-alt r/g b/g (xy) | eng/lrt r/g b/g | ENG as used (1.3km) vs LRT | norm10: lrt r/g b/g, eng r/g b/g")
for (alt, el), l in sorted(lrt.items()):
    e = eng[(alt, el)]; e13 = eng[(1.3, el)]
    o = l["own"]; f = l["own_refracted"]
    l10, e10 = lrt[(alt, 10.0)]["own"], eng[(alt, 10.0)]
    row = dict(alt=alt, el=el, lrt_rg=o["r/g"], lrt_bg=o["b/g"], lrt_xy=xy(o["rgb"]), lrt_refr_rg=f["r/g"], lrt_refr_bg=f["b/g"], app=f["apparent_elev_deg"],
               eng_rg=e["rg"], eng_bg=e["bg"], eng_xy=xy(e["e_rgb"]), used_rg=e13["rg"], used_bg=e13["bg"],
               lrt_rg_n=o["r/g"] / l10["r/g"], lrt_bg_n=o["b/g"] / l10["b/g"], eng_rg_n=e["rg"] / e10["rg"], eng_bg_n=e["bg"] / e10["bg"])
    out.append(row)
    print(f"{alt} {el:4.1f} | {o['r/g']:.3f} {o['b/g']:+.3f} ({row['lrt_xy'][0]:.3f},{row['lrt_xy'][1]:.3f}) | {f['r/g']:.3f} {f['b/g']:+.3f} | "
          f"{e['rg']:.3f} {e['bg']:.3f} ({row['eng_xy'][0]:.3f},{row['eng_xy'][1]:.3f}) | {e['rg']/o['r/g']:.3f} {e['bg']/o['b/g']:+.2f} | "
          f"{e13['rg']:.3f} {e13['bg']:.3f} | {row['lrt_rg_n']:.3f} {row['lrt_bg_n']:+.3f}, {row['eng_rg_n']:.3f} {row['eng_bg_n']:.3f}")
(H / "compare.json").write_text(json.dumps(out, indent=1))
