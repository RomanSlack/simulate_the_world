#!/usr/bin/env python3
"""poses_to_path.py POSES OUT.path.toml: turns an STW_POSE_LOG file (one drawn camera per frame
of a live replay: lat lon h heading pitch fov_y, degrees and metres) into a stw.path/1 file
with one key per path frame (t = i x 0.01 s), so `stw --path OUT --frames A:B` renders the
controller's exact frame sequence deterministically (render-core-0012: truth vs TAA on the
controller's motion)."""
import sys
rows = [l.split() for l in open(sys.argv[1]) if l.strip()]
out = ['format = "stw.path/1"', 'name = "pose-log"', 'planet = "wgs84"',
       f'description = "frame poses from {sys.argv[1]}"', '', '[[segment]]', 'kind = "fly"', 'name = "poses"', 'key = [']
prev = None
for i, (lat, lon, h, hd, pt, fov) in enumerate(rows):
    hd = float(hd)
    if prev is not None:  # unwrap heading so interpolation never takes the long way
        while hd - prev > 180: hd -= 360
        while hd - prev < -180: hd += 360
    prev = hd
    out.append(f'  {{ t = {i * 0.01:.2f}, position = [{lat}, {lon}, {h}], heading_deg = {hd:.6f}, pitch_deg = {pt}, roll_deg = 0.0, fov_y_deg = {fov} }},')
out.append(']')
open(sys.argv[2], 'w').write('\n'.join(out) + '\n')
print(f"{len(rows)} poses -> {sys.argv[2]}")
