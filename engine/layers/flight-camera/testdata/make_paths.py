#!/usr/bin/env python3
"""Writes the stw.path/1 test fixtures in this directory.

Usage: python3 make_paths.py   (from anywhere; writes next to this file)

These are flight-camera test fixtures and drafts for bench-0003, which owns
the real files in bench/paths/. Planet: sphere, R = 6,371,000 m (same as
stw_flight_camera::Sphere::EARTH).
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


def header(name, desc):
    return f'format = "stw.path/1"\nname = "{name}"\ndescription = "{desc}"\n\n'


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
def dive():
    tp = (40.5958, -111.7311, 3453.0)  # Twin Peaks (Broads Fork) summit, research 03
    common = dict(target=tp, heading=90.0, roll=0.0, fov=60.0)
    warm = [key(0.0, range_m=1e7, pitch=-85.0, **common), key(3.0, range_m=1e7, pitch=-85.0, **common)]
    # log10(range): ease in from the hover (the first 2 s drop only 0.02
    # decades, which makes the monotone cubic start with zero slope, so the
    # warm-to-dive join is velocity-continuous), then k = 0.46 /s, then a 2 s
    # ease into 2 m. Pitch holds -85 through B0, then eases to -20.
    # Over 5..13 s the rate ramps from about 0 to k, so that interval drops by
    # about half the full-rate amount (ramp_avg); a full-rate drop there would
    # force the cubic's rate above k mid-interval.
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
    # Pitch is defined at the hold keys and the end; interpolate the others
    # linearly in time between t = 13 and t_end so the PCHIP stays monotone.
    out = []
    for t, l, p in ks:
        if p is None:
            p = -85.0 + (t - 13.0) / (t_end - 13.0) * 65.0
        out.append(key(t, range_m=10.0 ** l, pitch=p, **common))
    desc = ("Phase 1 Dive draft: 3 s hover at 10^7 m, then orbit dive onto Twin Peaks at k = 0.46 /s "
            "(one decade per 5 s) to 2 m range, pitch -85 to -20 deg. flight-camera fixture; bench-0003 owns the real file.")
    return header("dive-orbit-to-valley", desc) + segment("orbit", "warm", warm) + "\n" + segment("orbit", "dive", out)


# ---- stress-1000mph-100m over a flat 1,300 m stand-in -------------------------
def stress():
    floor = 1300.0
    v = 447.04
    s_lat, s_lon, s_h = 40.700, -111.960, floor + 100.0
    S = ecef(s_lat, s_lon, s_h)
    d = view_dir(S, 180.0, -15.0)
    # Orbit pivot T: where the stress segment's first view ray hits the ground.
    # |S + r d| = R + floor, smallest positive r.
    b = dot(S, d)
    c = dot(S, S) - (R + floor) ** 2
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
        lat = s_lat - math.degrees(i * v / (R + s_h))
        fly.append(key(13.0 + i, position=(lat, s_lon, s_h), heading=180.0, pitch=-15.0))
    desc = ("Stand-in for stress-1000mph-100m over flat ground at 1,300 m (no DEM bake yet): 3 s hover 30 km up, "
            "10 s log-rate approach, 10 s level at 447.04 m/s 100 m AGL heading south, pitch -15 deg. Exit segment "
            "omitted (spec inconsistency, see README). Both joins are velocity breaks, as the spec defines them.")
    return (header("stress-1000mph-100m-standin", desc) + segment("orbit", "warm", warm) + "\n"
            + segment("orbit", "approach", approach, velocity_break=True) + "\n"
            + segment("fly", "stress", fly, velocity_break=True))


# ---- a 12-decade dive with uneven key spacing (overshoot test) ---------------
def twelve_decades():
    tgt = (40.5958, -111.7311, 3453.0)
    # Uneven spacing and uneven rates: the monotone cubic must not overshoot.
    ks = [(0.0, 7.0), (1.0, 6.9), (4.0, 4.0), (4.5, 3.9), (20.0, 1.0), (21.0, -2.0), (40.0, -4.9), (60.0, -5.0)]
    keys = [key(t, target=tgt, range_m=10.0 ** l, heading=0.0, pitch=-60.0) for t, l in ks]
    return header("twelve-decades", "10^7 m to 10^-5 m range, uneven keys (overshoot test)") + segment("orbit", "dive", keys)


if __name__ == "__main__":
    for name, text in [("dive-orbit-to-valley", dive()), ("stress-1000mph-100m-standin", stress()),
                       ("twelve-decades", twelve_decades())]:
        with open(os.path.join(HERE, name + ".path.toml"), "w") as f:
            f.write("# Generated by make_paths.py; edit that, not this.\n" + text)
        print("wrote", name)
