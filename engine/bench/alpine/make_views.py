"""Write bench/alpine/views.json from the resected poses ($STW_DATA/refs/alpine/poses/ID.json, best first)
and the photo manifest. Usage: python bench/alpine/make_views.py ID [ID...]"""
import json
import math
import sys
from pathlib import Path

from pyproj import Transformer

HERE = Path(__file__).resolve().parent
m = {o["id"]: o for o in json.load(open(HERE / "photos.manifest.json"))["photos"]}
vp = HERE / "views.json"
views = json.load(open(vp)) if vp.exists() else {}
for id in sys.argv[1:]:
    p = json.load(open(f"/data/stw/refs/alpine/poses/{id}.json"))[0]
    o = m[id]
    views[id] = dict(photo=o["file"], utc=o["utc"], aod550=o["aod550"], size=[1920, 1280],
                     pose=dict(lat=round(p["lat"], 7), lon=round(p["lon"], 7), heading_true=round(p["heading_true"], 3),
                               pitch=round(p["pitch"], 3), roll_fit=round(p["roll"], 3), hag=p["hag"],
                               heading_grid=round(p["heading_grid"], 3), fov_v_deg=round(2 * math.degrees(math.atan(640 / o["focal_px_1920"])), 4),
                               e=round(p["e"], 1), n=round(p["n"], 1), z_ground=round(p["z_ground"], 2),
                               skyline_median_px=round(p["median_px"], 2), skyline_p90_px=round(p["p90_px"], 2)))
if "aerial_sw" not in views:
    lon, lat = Transformer.from_crs(26912, 4326, always_xy=True).transform(448300, 4492300)
    views["aerial_sw"] = dict(
        about="Showcase, no photo: 500 m over the head of Albion Basin, looking SW at Cecret Lake, Sugarloaf and Devils "
              "Castle in low evening side light (the watershed 03-basin composition). Not scored.",
        utc="2023-07-22T01:30:00", aod550=0.10, size=[1920, 1080],
        pose=dict(lat=round(lat, 7), lon=round(lon, 7), heading_true=225.0, pitch=-16.0, hag=500.0, fov_v_deg=40.0))
vp.write_text(json.dumps(views, indent=1) + "\n")
print(", ".join(views))
