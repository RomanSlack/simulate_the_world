#!/usr/bin/env python3
"""Per-band cost table from the frame sidecars: stats.py $STW_DATA/spikes/s16/<tag>
Bands by camera height above the spot's ground (flight-camera's B0 to B4 distance bands).
Held frames (copies) are excluded."""
import glob
import json
import sys

BANDS = [("B0 orbit, 10,000 to 200 km", 2e5, 1e99), ("B1 200 to 10 km", 1e4, 2e5), ("B2 10 to 1 km", 1e3, 1e4),
         ("B3 1 km to 100 m", 100, 1e3), ("B4 100 m to 1.7 m", 0, 100)]
KEYS = ["terrain_primary", "terrain_sun_visibility", "sky_light_occlusion", "clouds_view_incl_ap", "atmosphere", "cloud_shadows", "surface_materials"]

rows = [json.load(open(f)) for f in sorted(glob.glob(sys.argv[1] + "/f*.json"))]
rows = [r for r in rows if "copy_of" not in r]
if not rows:
    sys.exit("no frames")
r0 = rows[0]
print(f"{r0['width']} x {r0['height']}, {r0['spp']} spp, {r0['sky_rays']} sky rays, {len(rows)} rendered frames, {r0['seconds']['cores']} threads")
print("| band | frames | " + " | ".join(KEYS) + " | CPU s / frame | wall s / frame (mean, max) |")
print("|---" * (len(KEYS) + 4) + "|")
tot_cpu = tot_wall = 0.0
for name, lo, hi in BANDS:
    b = [r for r in rows if lo <= r["agl_m"] < hi]
    if not b:
        continue
    m = {k: sum(r["seconds"]["cpu_s"][k] for r in b) / len(b) for k in KEYS}
    cpu = sum(m.values())
    walls = [r["seconds"]["render_wall"] for r in b]
    tot_cpu += sum(sum(r["seconds"]["cpu_s"][k] for k in KEYS) for r in b)
    tot_wall += sum(walls)
    print(f"| {name} | {len(b)} | " + " | ".join(f"{m[k]:.1f}" for k in KEYS) + f" | {cpu:.0f} | {sum(walls)/len(walls):.1f}, {max(walls):.1f} |")
print(f"total CPU {tot_cpu/3600:.2f} h, wall {tot_wall/3600:.2f} h")
