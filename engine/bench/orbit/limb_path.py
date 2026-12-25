"""Held camera poses for the limb, terminator and night stills from orbit (orbit lane).

View k is path frame 200 k + 50; see VIEWS for the poses and the instants they are made for.
Real photos of the same kind are named beside each pose (NASA image ids, public domain).

  python3 limb_path.py OUT.path.toml day|night
"""
import sys

# name, lat, lon, km, heading, pitch, vertical fov
VIEWS = {
    # --utc 2026-10-02T00:30: the sun sets along about 97 W
    "day": [
        ("disc-terminator", 25.0, -120.0, 35786, 0.0, -89.9, 20.0),
        ("limb-day", 40.0, -150.0, 400, 270.0, -17.0, 30.0),       # iss034e048455, sts112-708-002
        ("limb-terminator", 40.0, -100.0, 400, 340.0, -20.0, 45.0),  # iss027e012224
        ("limb-sunset", 40.0, -69.5, 400, 275.0, -19.0, 10.0),     # iss028e007274
        ("limb-sunset-wide", 40.0, -69.5, 400, 275.0, -20.0, 35.0),  # iss023e057948
    ],
    # --utc 2026-10-26T07:00 (full Moon high over Utah) or 2026-10-10T08:00 (new Moon)
    "night": [
        ("limb-night", 38.0, -120.0, 420, 60.0, -18.0, 50.0),      # iss074e0472536
        ("nadir-night", 38.0, -125.0, 420, 0.0, -60.0, 50.0),      # iss073e0824860
        ("disc-night", 35.0, -112.0, 9988, 0.0, -89.9, 60.0),
    ],
}


def main():
    out, views = sys.argv[1], VIEWS[sys.argv[2]]
    lines = ['format = "stw.path/1"', 'name = "orbit-limb"', 'planet = "wgs84"',
             'description = "bench/orbit/limb_path.py; view k is path frame 200 k + 50"', ""]

    def key(v):
        return (f"position = [{v[1]:.6f}, {v[2]:.6f}, {v[3] * 1000:.1f}], heading_deg = {v[4]:.3f}, "
                f"pitch_deg = {v[5]:.3f}, roll_deg = 0.0, fov_y_deg = {v[6]:g} }}")

    def seg(name, t0, a, t1, b):
        return ["[[segment]]", 'kind = "fly"', f'name = "{name}"', "velocity_break = true", "key = [",
                f"  {{ t = {t0:.2f}, " + key(a) + ",", f"  {{ t = {t1:.2f}, " + key(b) + ",", "]", ""]
    for k, v in enumerate(views):
        lines += seg(v[0], 2 * k, v, 2 * k + 1, v)
        if k + 1 < len(views):
            lines += seg(f"to-{views[k + 1][0]}", 2 * k + 1, v, 2 * k + 2, views[k + 1])
    open(out, "w").write("\n".join(lines))


if __name__ == "__main__":
    main()
