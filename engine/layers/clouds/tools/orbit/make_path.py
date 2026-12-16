"""Nadir altitude stack over one spot for the orbit-cloud scorecard (clouds-0021).

Writes an `stw.path/1` file: one held segment per view, view k from t = 2k to 2k + 1 s, with a
transition segment to the next view in between (segments must join), so the shot for view k
is path frame 200 k + 50. Every view looks straight down (pitch -89.9 deg,
heading 0: image up is north) from the ellipsoidal height given, so score.py can map each
pixel to the ground without reading anything from the engine.

  python3 make_path.py OUT.path.toml LAT LON [ALT_KM:FOV_DEG ...]
"""
import sys

VIEWS = [(3000, 40), (1000, 50), (300, 50), (60, 60), (10, 70)]


def main():
    out, lat, lon = sys.argv[1], float(sys.argv[2]), float(sys.argv[3])
    views = [tuple(float(x) for x in a.split(":")) for a in sys.argv[4:]] or VIEWS
    lines = ['format = "stw.path/1"', 'name = "orbit-nadir-stack"', 'planet = "wgs84"',
             f'description = "clouds-0021 nadir stack over {lat} {lon}: '
             + ", ".join(f"{a:g} km fov {f:g}" for a, f in views)
             + '; view k is path frame 200 k + 50."', ""]

    def key(alt, fov):
        return (f'position = [{lat:.6f}, {lon:.6f}, {alt * 1000:.1f}], heading_deg = 0.0, '
                f'pitch_deg = -89.9, roll_deg = 0.0, fov_y_deg = {fov:g} }}')

    def seg(name, t0, a, t1, b):
        return ["[[segment]]", 'kind = "fly"', f'name = "{name}"', "velocity_break = true", "key = [",
                f"  {{ t = {t0:.2f}, " + key(*a) + ",", f"  {{ t = {t1:.2f}, " + key(*b) + ",", "]", ""]
    for k, v in enumerate(views):
        lines += seg(f"nadir-{v[0]:g}km", 2 * k, v, 2 * k + 1, v)
        if k + 1 < len(views):
            lines += seg(f"to-{views[k + 1][0]:g}km", 2 * k + 1, v, 2 * k + 2, views[k + 1])
    open(out, "w").write("\n".join(lines))


if __name__ == "__main__":
    main()
