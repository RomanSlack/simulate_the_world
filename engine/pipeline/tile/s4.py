"""The S4 area as two builds (task data-pipeline-0004):

    python -I pipeline/run.py tile.s4 glo30    # Copernicus GLO-30 tile N40 W112
    python -I pipeline/run.py tile.s4 lidar    # 3DEP 1 m tile x43y450 (2023 where present, else 2020)
    python -I pipeline/run.py tile.s4 fused    # the same tile from the Fuse stage output
                                               # (run `fuse.lidar` first; data-pipeline-0006)

Each is pyramided from its sample level to the cube-face root. GLO-30 and lidar are separate
builds: blending Copernicus into the lidar across levels is not done yet (pipeline/README.md,
Fuse); `fused` blends the three lidar collections only.
"""
import hashlib
import json
import sys
import time

import numpy as np

from .. import RAW, STW, catalog, geo
from . import build
from .sources import CopernicusTiles, IndexedRaster, Priority, ProjectedRaster

TWIN_PEAKS = (40.5958, -111.7311)


def sample_level(post_m, lat, lon):
    """Sample level rule (pipeline/README.md): the coarsest level whose local mean cell edge
    (sqrt of the cell area at this point) is at most 1.1 x the source post spacing."""
    for lv in range(0, 31):
        f, i, j, _, _ = geo.latlon_to_cell(np.array([lat]), np.array([lon]), lv)
        edge = float(np.sqrt(geo.cell_area(f, lv, i, j))[0])
        if edge <= 1.1 * post_m:
            return lv, edge
    raise ValueError("no level")


def glo30(workers):
    it = catalog.load("copernicus-glo30-utah")
    items = catalog.gate([it, catalog.load("egm2008-2_5")], "open")
    src = CopernicusTiles({(40, -112): RAW / "copernicus_glo30/Copernicus_DSM_COG_10_N40_00_W112_00_DEM.tif"},
                          it.datum, res_code="10")
    lv, edge = sample_level(30.87, *TWIN_PEAKS)   # 1 arc-second of latitude = 30.87 m
    scale = 0.125
    assert scale <= it.p["stw:vertical_sigma_m"] / 4
    pages = build.pages_for_latlon_box(40.0, 41.0, -112.0, -111.0, lv - 8)
    print(f"GLO-30 N40W112: sample level {lv} (local cell edge {edge:.1f} m), {len(pages)} pages", flush=True)
    b = build.Builder("s4-glo30-n40w112", src, lv, scale, items, "open",
                      {"source": "copernicus-glo30-utah", "tile": "N40W112", "local_cell_edge_m": round(edge, 2)},
                      workers=workers, chunk=8)
    return b.run(pages)


def lidar(workers):
    a23 = catalog.load("usgs-3dep-1m-ut-2023-saltlakeco")
    a20 = catalog.load("usgs-3dep-1m-ut-statewide-ncentral-2020")
    items = catalog.gate([a23, a20, catalog.load("geoid18-conus"), catalog.load("geoid12b-conus")], "open")
    src = Priority([ProjectedRaster(catalog.local(a23.doc["assets"]["dem"]["stw:local_path"]), a23.datum),
                    ProjectedRaster(catalog.local(a20.doc["assets"]["dem"]["stw:local_path"]), a20.datum)])
    lv, edge = sample_level(1.0, *TWIN_PEAKS)
    scale = 1.0 / 64
    assert scale <= min(a23.p["stw:vertical_sigma_m"], a20.p["stw:vertical_sigma_m"]) / 4
    # tile x43y450: UTM 12N E 430-440 km, N 4490-4500 km -> lat/lon box with margin
    pages = build.pages_for_latlon_box(40.555, 40.655, -111.83, -111.70, lv - 8, step=0.0005)
    print(f"lidar x43y450: sample level {lv} (local cell edge {edge:.2f} m), {len(pages)} candidate pages", flush=True)
    b = build.Builder("s4-lidar1m-x43y450", src, lv, scale, items, "open",
                      {"source": "3DEP 1 m 2023 SL County over 2020 QL1 (priority, no fuse)", "tile": "x43y450",
                       "local_cell_edge_m": round(edge, 3)},
                      workers=workers, chunk=8)
    return b.run(pages)


def fused(workers):
    """Tile x43y450 from pipeline.fuse.lidar's raster (bias-corrected, feathered collections)."""
    fz = STW / "derived/fuse/x43y450"
    res = json.loads((fz / "fuse.json").read_text())
    if res.get("quick"):
        raise ValueError(f"{fz} is a quick-mode fuse")
    ids = [v["item"] for v in res["bias_table"].values()]
    lid = [catalog.load(i) for i in ids]
    items = catalog.gate(lid + [catalog.load("geoid18-conus"), catalog.load("geoid12b-conus")], "open")
    # source.tif values are positions in pipeline.fuse.lidar.ITEMS; map them to manifest order
    from ..fuse.lidar import ITEMS
    src = IndexedRaster(fz / "fused_h.tif", res["output_datum"], fz / "source.tif",
                        {k: ids.index(i) for k, i in enumerate(ITEMS)})
    lv, edge = sample_level(1.0, *TWIN_PEAKS)
    scale = 1.0 / 64
    assert scale <= min(it.p["stw:vertical_sigma_m"] for it in lid) / 4
    pages = build.pages_for_latlon_box(40.555, 40.655, -111.83, -111.70, lv - 8, step=0.0005)
    print(f"fused x43y450: sample level {lv}, {len(pages)} candidate pages", flush=True)
    fuse = {"stage": "pipeline/fuse/lidar.py",
            "fused_raster_sha256": hashlib.sha256((fz / "fused_h.tif").read_bytes()).hexdigest(),
            "bias_table": res["bias_table"], "unhuman_mask_version": res["epoch_change_mask"]["version"],
            "params": res["params"], "pipeline/seam_step_m": res["pipeline/seam_step_m"]}
    b = build.Builder("s4-lidar1m-x43y450-fused", src, lv, scale, items, "open",
                      {"source": "3DEP 1 m 2013, 2020, 2023 fused (bias fields, shifts, 16-sample feather)",
                       "tile": "x43y450", "local_cell_edge_m": round(edge, 3)},
                      workers=workers, chunk=8, fuse=fuse)
    return b.run(pages)


if __name__ == "__main__":
    np.seterr(invalid="ignore")
    which = sys.argv[1]
    w = int(sys.argv[2]) if len(sys.argv) > 2 else build.workers_default()
    t0 = time.time()
    levels = {"glo30": glo30, "lidar": lidar, "fused": fused}[which](w)
    for pl, lv in sorted(levels.items()):
        es = lv["entries"]
        print(f"  L{pl:02d} pages {len(es):6d} bytes {sum(e[7] for e in es) / 1e6:9.2f} MB  worst q {lv['worst_quant_err_m']:.4f} m  {lv['seconds']:.0f} s")
    print(f"total {time.time() - t0:.0f} s")
