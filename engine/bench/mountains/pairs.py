"""Save a pose-matched (photo, engine) pair for the state-to-pixels dataset (docs/research/09, ai-0004):
$STW_DATA/refs/pairs/VIEW/ gets photo.jpg, beauty.png (live engine at the solved pose), aux/*.png (the
debug views render.sh dumps with PAIRS=1), region.png / sky.png / wires.png (the scorecard masks),
depth_m.npy and normal_enu.npy (DEM ray-cast at the pose, dist.py), and pair.json (pose, time, sources).
The app has no G-buffer dump yet (depth, normal, albedo, material and cover ids): the DEM depth and
normals and the debug views stand in until it does.
  /data/stw/.venv/bin/python bench/mountains/pairs.py VIEW RENDER_DIR"""
import json
import shutil
import sys
from pathlib import Path

import numpy as np
from PIL import Image

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import score  # noqa: E402

DATA = Path("/data/stw")
v, rdir = sys.argv[1], Path(sys.argv[2])
V = json.loads((HERE / "views.json").read_text())[v]
V["photo_path"] = str(DATA / V["photo"])
o = DATA / "refs/pairs" / v; (o / "aux").mkdir(parents=True, exist_ok=True)
shutil.copy(V["photo_path"], o / "photo.jpg")
ph = np.asarray(Image.open(V["photo_path"]).convert("RGB")).astype(np.float64)
H, W = ph.shape[:2]
Image.open(rdir / "shot-00000.ppm").save(o / "beauty.png")
for d in sorted((rdir / "aux").glob("*/shot-00000.ppm")) if (rdir / "aux").exists() else []:
    Image.open(d).save(o / "aux" / f"{d.parent.name}.png")
M, sky, wires = score.region(V, ph)
for n, m in (("region", M), ("sky", sky), ("wires", wires)):
    Image.fromarray((m * 255).astype(np.uint8)).save(o / f"{n}.png")
b = DATA / "derived/bench/mountains"
for src, dst in ((f"{v}_dist.npy", "depth_m.npy"), (f"{v}_normal.npy", "normal_enu.npy")):
    if (b / src).exists():
        shutil.copy(b / src, o / dst)
(o / "pair.json").write_text(json.dumps({"view": v, "photo": V["photo"], "utc": V["utc"], "pose": V["pose"], "size": [W, H],
    "about": V.get("about"), "missing": "engine G-buffer (depth, normal, albedo, material and cover ids): no dump in apps/stw yet; depth_m / normal_enu are from the 5 m lidar DEM, not the engine"}, indent=1))
print("pair saved:", o, sorted(p.name for p in o.iterdir()))
