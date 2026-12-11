"""Gallery figure for ecology-0003: BpS communities over the Dive AOI by vegetation group, and
community area with whether each community is resolved (structure + composition).

    /data/stw/tools/venv-eco/bin/python -I layers/ecology/tools/figures.py <out.png>
"""
import sys
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402
import pandas as pd  # noqa: E402
import rasterio  # noqa: E402
from matplotlib.colors import ListedColormap  # noqa: E402
from matplotlib.patches import Patch  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parent))
from build_tables import load_aoi, lut  # noqa: E402
from common import TABLES  # noqa: E402

# reference categorical palette, fixed order (dataviz skill, references/palette.md, light mode)
GROUPS = [("Shrubland", "#257de0"), ("Hardwood", "#f47230"), ("Conifer", "#008a17"),
          ("Hardwood-Conifer", "#6a4ce2"), ("Riparian", "#00b894"), ("Grassland", "#f2a600"),
          ("Barren / sparse", "#8c8c8c"), ("Open water", "#d6dde6")]


def group_of(groupveg):
    if groupveg in ("Barren-Rock/Sand/Clay", "Sparse", "Barren"):
        return "Barren / sparse"
    if groupveg == "Open Water":
        return "Open water"
    return groupveg if groupveg in dict(GROUPS) else "Barren / sparse"


def main(out):
    lutd, _ = lut()
    r = load_aoi()
    comm = pd.read_csv(TABLES / "communities.csv")
    gidx = {g: i for i, (g, _) in enumerate(GROUPS)}
    v2g = {int(v): gidx[group_of(g)] for v, g in zip(lutd.VALUE, lutd.GROUPVEG)}
    img = np.vectorize(lambda v: v2g.get(int(v), gidx["Open water"]), otypes=[np.int16])(r["bps"]).astype(float)
    img[~r["aoi"]] = np.nan
    e = r["elev"].astype(float)
    gy, gx = np.gradient(e, 30.0)
    hs = np.clip(0.6 + 0.4 * ((-gx - gy) / np.sqrt(2)) / np.hypot(1, np.hypot(gx, gy)), 0, 1)

    fig = plt.figure(figsize=(13, 6.4), dpi=110)
    ax = fig.add_axes([0.0, 0.06, 0.42, 0.84])
    cmap = ListedColormap([c for _, c in GROUPS])
    ax.imshow(img, cmap=cmap, vmin=-0.5, vmax=len(GROUPS) - 0.5, interpolation="nearest")
    ax.imshow(np.where(r["aoi"], hs, np.nan), cmap="gray", alpha=0.35, vmin=0, vmax=1)
    ax.set_axis_off()
    ax.set_title("LANDFIRE BpS (pre-settlement) by group, Dive AOI, 2,828 km$^2$", fontsize=11, loc="left")
    ax.legend(handles=[Patch(color=c, label=g) for g, c in GROUPS], loc="lower left", fontsize=8, frameon=True)
    ax.text(0.0, -0.04, "-112.25 to -111.55 E, 40.42 to 40.85 N; 30 m; hillshade from USGS 3DEP 1/3\"",
            transform=ax.transAxes, fontsize=8, color="#666666")

    bx = fig.add_axes([0.70, 0.08, 0.27, 0.82])
    c = comm[comm.model_code != "11"].sort_values("aoi_km2", ascending=False).head(20)[::-1]
    cols = [dict(GROUPS)[group_of(g)] for g in c.groupveg]
    y = np.arange(len(c))
    bx.barh(y, c.aoi_km2, color=cols, height=0.72, edgecolor="white", linewidth=1)
    for yi, (km, res, src) in enumerate(zip(c.aoi_km2, c.resolved, c.composition_sources.fillna(""))):
        tag = src.replace(";ssurgo_esd_forest_understory", "").replace("ssurgo_esd_forest_understory", "").replace("ssurgo_esd", "esd").replace("fia_trees", "fia").replace(";", "+")
        bx.text(km + 8, yi, (tag or "barren") if res else "not resolved", va="center", fontsize=7,
                color="#191919" if res else "#c0392b")
    lab = [f"{n[:44]} ({m.split('_')[0]})" for n, m in zip(c.name, c.model_code)]
    bx.set_yticks(y, lab, fontsize=7.5)
    bx.set_xlabel("area in AOI, km$^2$ (label: composition source)", fontsize=8)
    bx.spines[["top", "right"]].set_visible(False)
    bx.grid(axis="x", color="#e5e5e5", linewidth=0.6)
    bx.set_axisbelow(True)
    bx.set_xlim(0, 860)
    bx.set_title("20 largest land communities (BpS models)", fontsize=11, loc="left")
    fig.savefig(out)
    print(out)


if __name__ == "__main__":
    main(sys.argv[1])
