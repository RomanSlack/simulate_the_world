"""Path through review poses, so one engine start renders them all.

    python3 layers/deadwood/tools/tour.py OUT.path.toml "name:lat,lon,heading,pitch,eye,fov" ...

Prints name=frame of each stop, for `stw --shots`. Eye heights come from the local terrain pages.
"""
import math
import struct
import sys

STEP = 200  # frames from stop to stop; --warm repeats the shot's own frame, so no hold is needed


def st(u):
    return 0.5 * math.sqrt(1 + 3 * u) if u >= 0 else 1 - 0.5 * math.sqrt(1 - 3 * u)


def height(lat, lon, root="/data/stw/derived/terrain/v4"):
    a, b = math.radians(lat), math.radians(lon)
    x, y, z = math.cos(a) * math.cos(b), math.cos(a) * math.sin(b), math.sin(a)
    for lev in (21, 20, 19, 18, 17):
        n = 1 << lev
        i, j = int(st(z / y) * n), int(st(-x / y) * n)
        with open(f"{root}/L{lev}.pages", "rb") as f:
            f.seek(12)
            count, side = struct.unpack("<II", f.read(8))
            head = f.read(28 * count)
            for k in range(count):
                face, pi, pj, off, scale = struct.unpack_from("<IIIff", head, 28 * k)
                if (face, pi, pj) == (4, i >> 6, j >> 6):
                    f.seek(20 + 28 * count + 2 * side * side * k + 2 * (((j & 63) + 2) * side + (i & 63) + 2))
                    return off + scale * struct.unpack("<H", f.read(2))[0]
    raise SystemExit(f"no terrain at {lat},{lon}")


out, stops = sys.argv[1], sys.argv[2:]
if len(stops) == 1:
    stops.append(stops[0].replace(":", "_:"))  # a path needs two keys
keys, frames = [], []
for n, s in enumerate(stops):
    name, v = s.split(":")
    lat, lon, head, pitch, eye, fov = map(float, v.split(","))
    h = height(lat, lon) + eye
    # a path runs at 100 frames a second (flight-camera DT)
    keys.append(f"  {{ t = {n * STEP / 100}, position = [{lat},{lon},{h:.2f}], heading_deg = {head}, pitch_deg = {pitch}, roll_deg = 0.0, fov_y_deg = {fov} }},")
    frames.append(f"{name}={n * STEP}")
open(out, "w").write('format = "stw.path/1"\nname = "deadwood-tour"\nplanet = "wgs84"\ndescription = "Review stops"\n[[segment]]\nkind = "fly"\nname = "stops"\nkey = [\n' + "\n".join(keys) + "\n]\n")
print(" ".join(frames))
