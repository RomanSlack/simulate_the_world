#!/usr/bin/env python3
"""Writes the bench golden paths (stw.path/1) in this directory.

Usage: python3 bench/paths/make_paths.py   (writes next to this file)

Adapted from layers/flight-camera/testdata/make_paths.py (the drafts). Planet:
sphere, R = 6,371,000 m (stw_flight_camera::Sphere::EARTH). Definitions:
layers/flight-camera/README.md, "The bench stress path" and "Phase 1 Dive path".

Changes from the flight-camera drafts (bench-0003):
- stress-1000mph-100m gets its exit segment, using S1's exit as flight-camera
  open question 6 proposed: over 3 s, height above ground falls log-linearly
  from 100 m to 2 m and horizontal speed log-linearly from 447.04 to 0.5 m/s.
  (Constant v/d = 4.47 /s to 2 m, as the spec table says, takes 0.88 s, not 3 s.)
  At the end the camera still descends at 2.6 m/s, so v/d ends at 1.33 /s, not 0.25.
- The heights assume flat ground at 1,300 m (stress) and the summit at 3,453 m
  (Dive). Real AGL baking against Copernicus GLO-30 is flight-camera-0004.
"""
import math
import os

R = 6_371_000.0
HERE = os.path.dirname(os.path.abspath(__file__))
K = 0.46                      # Dive rate, 1/s
DEC_PER_S = K / math.log(10)  # 0.1998 decades per second


def fmt(x):
    return repr(float(x))


def key(t, *, target=None, range_m=None, position=None, heading, pitch, roll=0.0, fov=60.0):
    parts = [f"t = {fmt(t)}"]
    if target is not None:
        parts.append("target = [" + ", ".join(fmt(v) for v in target) + "]")
        parts.append(f"range_m = {fmt(range_m)}")
    else:
        parts.append("position = [" + ", ".join(fmt(v) for v in position) + "]")
    parts += [f"heading_deg = {fmt(heading)}", f"pitch_deg = {fmt(pitch)}",
              f"roll_deg = {fmt(roll)}", f"fov_y_deg = {fmt(fov)}"]
    return "[[segment.key]]\n" + "\n".join(parts) + "\n"


def segment(kind, name, keys, velocity_break=False):
    s = f'[[segment]]\nkind = "{kind}"\nname = "{name}"\n'
    if velocity_break:
        s += "velocity_break = true\n"
    return s + "\n" + "\n".join(keys)


def header(name, desc, planet=None):
    p = f'planet = "{planet}"\n' if planet else ""
    return f'format = "stw.path/1"\nname = "{name}"\n{p}description = "{desc}"\n\n'


# ---- vector helpers on the sphere -------------------------------------------
def ecef(lat, lon, h):
    la, lo = math.radians(lat), math.radians(lon)
    r = R + h
    return (r * math.cos(la) * math.cos(lo), r * math.cos(la) * math.sin(lo), r * math.sin(la))


def geo(p):
    x, y, z = p
    r = math.sqrt(x * x + y * y + z * z)
    return (math.degrees(math.asin(z / r)), math.degrees(math.atan2(y, x)), r - R)


def enu(p):
    lat, lon, _ = geo(p)
    la, lo = math.radians(lat), math.radians(lon)
    e = (-math.sin(lo), math.cos(lo), 0.0)
    n = (-math.sin(la) * math.cos(lo), -math.sin(la) * math.sin(lo), math.cos(la))
    u = (math.cos(la) * math.cos(lo), math.cos(la) * math.sin(lo), math.sin(la))
    return e, n, u


def add(a, b, s=1.0):
    return tuple(x + s * y for x, y in zip(a, b))


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def view_dir(p, heading, pitch):
    e, n, u = enu(p)
    h, pi = math.radians(heading), math.radians(pitch)
    d = add(add((0, 0, 0), e, math.cos(pi) * math.sin(h)), n, math.cos(pi) * math.cos(h))
    return add(d, u, math.sin(pi))


# ---- dive-orbit-to-valley ----------------------------------------------------
def dive(name="dive-orbit-to-valley", tp=(40.5958, -111.7311, 3453.0), planet=None, desc=None):
    # default tp: Twin Peaks (Broads Fork) summit, research 03
    common = dict(target=tp, heading=90.0, roll=0.0, fov=60.0)
    warm = [key(0.0, range_m=1e7, pitch=-85.0, **common), key(3.0, range_m=1e7, pitch=-85.0, **common)]
    # log10(range): ease in from the hover (the first 2 s drop only 0.02
    # decades, so the monotone cubic starts with zero slope and the warm-to-dive
    # join is velocity-continuous), then k = 0.46 /s, then a 2 s ease into 2 m.
    # Pitch holds -85 through B0, then eases to -20.
    l0, l1 = 7.0, 6.98
    ramp_avg = 0.55 * DEC_PER_S
    l13 = l1 - 8.0 * ramp_avg
    l_end = math.log10(2.0)
    l_a = l_end + 0.25
    t_a = 13.0 + (l13 - l_a) / DEC_PER_S
    t_end = t_a + 2.0
    t_mid = 20.0
    l_mid = l13 - (t_mid - 13.0) * DEC_PER_S
    ks = [(3.0, l0, -85.0), (5.0, l1, -85.0), (13.0, l13, -85.0), (t_mid, l_mid, None),
          (t_a, l_a, None), (t_end, l_end, -20.0)]
    out = []
    for t, l, p in ks:
        if p is None:
            p = -85.0 + (t - 13.0) / (t_end - 13.0) * 65.0
        out.append(key(t, range_m=10.0 ** l, pitch=p, **common))
    desc = desc or ("Phase 1 Dive: 3 s hover at 10^7 m range, then an orbit dive onto Twin Peaks (40.5958 N 111.7311 W, "
                    "summit 3,453 m) at k = 0.46 /s (one decade per 5 s) to 2 m range, pitch -85 to -20 deg. "
                    "Segments: warm (unscored), dive (scored per band).")
    return header(name, desc, planet) + segment("orbit", "warm", warm) + "\n" + segment("orbit", "dive", out)


# ---- dive-orbit-to-valley-wgs84 (render-core-0010; NOT a golden path, no pinned hashes) ----
# The golden dive names no planet, so it is evaluated on the R = 6,371 km sphere, and its
# 3,453 m target is in the air: on WGS84 the terrain under (40.5958, -111.7311) is at
# 2,886.32 m ellipsoidal (terrain height_at, vertex level 32, pages v1), so the golden dive
# ends 569 m above the ground. This copy keeps every key and moves the target onto the
# ground on WGS84, so the last pose is 0.68 m above it (2 m range at -20 deg pitch). The
# landing site is still the golden path's point on the Broads Fork slope; moving it to a
# graminoid community (ecology-0003) is a follow-up for flight-camera and bench.
def dive_wgs84():
    desc = ("Phase 1 Dive on WGS84 with a ground-level end: as dive-orbit-to-valley (k = 0.46 /s, 2 m final range, "
            "pitch -85 to -20 deg) but the target (40.5958 N 111.7311 W) is on the terrain at 2,886.32 m ellipsoidal. "
            "Not a golden path (no pinned hashes); the Dive app's default.")
    return dive("dive-orbit-to-valley-wgs84", (40.5958, -111.7311, 2886.32), "wgs84", desc)


# ---- stress-1000mph-100m -------------------------------------------------------
FLOOR = 1300.0       # flat-ground assumption until the DEM bake (flight-camera-0004)
V = 447.04           # 1000 mph, m/s
S_LAT, S_LON = 40.700, -111.960
AGL = 100.0
EXIT_S = 3.0
EXIT_AGL_END = 2.0
EXIT_V_END = 0.5


def exit_offset(tau):
    """Horizontal distance (m) and AGL (m) tau seconds into the exit segment."""
    rv = EXIT_V_END / V
    s = V * EXIT_S / -math.log(rv) * (1.0 - rv ** (tau / EXIT_S))
    agl = AGL * (EXIT_AGL_END / AGL) ** (tau / EXIT_S)
    return s, agl


def stress():
    s_h = FLOOR + AGL
    S = ecef(S_LAT, S_LON, s_h)
    d = view_dir(S, 180.0, -15.0)
    # Orbit pivot T: where the stress segment's first view ray hits the ground.
    b = dot(S, d)
    c = dot(S, S) - (R + FLOOR) ** 2
    r_end = -b - math.sqrt(b * b - c)
    T = add(S, d, r_end)
    t_lat, t_lon, t_h = geo(T)
    # Heading and pitch of d in T's local frame, so the orientation also joins.
    e, n, u = enu(T)
    pitch_t = math.degrees(math.asin(dot(d, u)))
    heading_t = math.degrees(math.atan2(dot(d, e), dot(d, n)))
    tgt = (t_lat, t_lon, t_h)
    warm = [key(t, target=tgt, range_m=30_000.0, heading=heading_t, pitch=-90.0) for t in (0.0, 3.0)]
    approach = [key(3.0, target=tgt, range_m=30_000.0, heading=heading_t, pitch=-90.0),
                key(13.0, target=tgt, range_m=r_end, heading=heading_t, pitch=pitch_t)]
    fly = []
    for i in range(11):
        lat = S_LAT - math.degrees(i * V / (R + s_h))
        fly.append(key(13.0 + i, position=(lat, S_LON, s_h), heading=180.0, pitch=-15.0))
    track = 10 * V
    ex = []
    for i in range(31):
        tau = i * 0.1
        s, agl = exit_offset(tau)
        lat = S_LAT - math.degrees((track + s) / (R + s_h))
        ex.append(key(23.0 + tau, position=(lat, S_LON, FLOOR + agl), heading=180.0, pitch=-15.0))
    desc = ("Bench stress path (flight-camera spec): 3 s hover 30 km up (warm, unscored), 10 s log-rate orbit "
            "approach to the stress start, 10 s level at 447.04 m/s (1000 mph) 100 m above flat ground at 1,300 m "
            "heading south, pitch -15 deg, then a 3 s exit to 2 m AGL and 0.5 m/s (S1's exit). Start 40.700 N "
            "111.960 W. Heights assume flat ground until the DEM bake (flight-camera-0004).")
    return (header("stress-1000mph-100m", desc) + segment("orbit", "warm", warm) + "\n"
            + segment("orbit", "approach", approach, velocity_break=True) + "\n"
            + segment("fly", "stress", fly, velocity_break=True) + "\n"
            + segment("fly", "exit", ex, velocity_break=True))


if __name__ == "__main__":
    for name, text in [("dive-orbit-to-valley", dive()), ("stress-1000mph-100m", stress()),
                       ("dive-orbit-to-valley-wgs84", dive_wgs84())]:
        with open(os.path.join(HERE, name + ".path.toml"), "w") as f:
            f.write("# Generated by make_paths.py; edit that, not this.\n" + text)
        print("wrote", name)
    s, _ = exit_offset(EXIT_S)
    lat_end = S_LAT - math.degrees((10 * V + s) / (R + FLOOR + AGL))
    print(f"stress exit ends at lat {lat_end!r}, lon {S_LON!r} (track length {10 * V + s:.1f} m)")
