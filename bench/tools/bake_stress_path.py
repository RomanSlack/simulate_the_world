#!/usr/bin/env python3
"""Bakes the bench stress path `stress-1000mph-100m` over real terrain
(flight-camera-0004).

Definition: layers/flight-camera/README.md, "The bench stress path". This bakes
the heights the stand-in path assumed flat: the stress segment flies 100 m above
Copernicus GLO-30 (EGM2008 heights plus the EGM2008 undulation N, so ellipsoidal
WGS84 heights), and the file declares `planet = "wgs84"` so the flight-camera
evaluator places it on the ellipsoid.

Track: start 40.700 N 111.960 W, due south along the meridian (heading 180,
pitch -15, FOV 60), 10 s. Heights and speed (spec change, see the README log):
- Height = terrain low-passed along the track (Gaussian, sigma 100 m) + 100 m.
  GLO-30 is a surface model (roofs, trees): following it to +-2 m needs vertical
  speeds up to 130 m/s, a camera shake of about 14 px; with sigma 100 m the climb
  stays under 2.8 degrees (vz <= 22 m/s).
- Speed = R_max x AGL (R_max = 4.4704 /s): the residual AGL (96 to 104 m) is
  absorbed by speed (429 to 466 m/s, mean 447.0), so v/d stays at the cap.
  Keys every 0.05 s (22 m, finer than the 23 to 31 m DEM posts).
Warm and approach as in the bench's stand-in (bench/paths/make_paths.py on the
bench-0003 branch): 3 s hover 30 km above the point where the stress segment's
first view ray meets the terrain, then a 10 s log-rate orbit approach that ends
exactly at the stress start. Exit: S1's exit (3 s, AGL 100 m to 2 m and
horizontal speed 447.04 to 0.5 m/s, both log-linear), over terrain that blends
from the smoothed surface to the raw surface as AGL falls.

Terrain samples: bicubic Catmull-Rom (Keys, a = -0.5) on the GLO-30 posts,
which are pixel-is-point at whole arc-seconds (S4). N: PROJ vgridshift with
us_nga_egm08_25.tif, network off.

Deterministic: same DEM bytes and grid give the same path bytes (outputs are
rounded: 1e-10 deg, 0.1 mm); `--check` bakes twice and compares.

Usage:
  /data/stw/.venv/bin/python -I bench/tools/bake_stress_path.py [--out FILE] [--check]
Writes the path (default bench/paths/stress-1000mph-100m-glo30.path.toml) and,
under $STW_DATA/derived/flight-camera/stress-1000mph-100m/, the DEM corridor
(raw posts, f32 little-endian) and its JSON description for the engine-side
AGL check (`cargo run -p stw-flight-camera --example stress-agl`), plus a bake
report.
"""
import argparse
import hashlib
import json
import math
import os
import sys
from pathlib import Path

import numpy as np
import pyproj
import rasterio
from pyproj import Transformer
from scipy.integrate import cumulative_trapezoid
from scipy.ndimage import gaussian_filter1d

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
REPO = Path(__file__).resolve().parents[2]
TILE = STW / "raw/copernicus_glo30/Copernicus_DSM_COG_10_N40_00_W112_00_DEM.tif"
GRID = "us_nga_egm08_25.tif"
OUT_DIR = STW / "derived/flight-camera/stress-1000mph-100m"

S_LAT, S_LON = 40.700, -111.960
AGL = 100.0
R_MAX = 4.4704           # 447.04 m/s at 100 m, flight-camera R_max (4.47 /s to 3 digits)
V = 447.04               # 1000 mph
SIGMA_M = 100.0          # along-track low-pass of the terrain for the camera height
KEY_DT = 0.05            # stress keys, s
T_WARM, T_APPROACH, T_STRESS, T_EXIT = 3.0, 10.0, 10.0, 3.0
EXIT_AGL_END, EXIT_V_END = 2.0, 0.5
FINE = 0.5               # along-track sampling, m
TERRAIN_RANGE = (1280.0, 1400.0)  # provisional spec band for terrain along the track

pyproj.network.set_network_enabled(False)
pyproj.datadir.append_data_dir(str(STW / "proj"))
N_TF = Transformer.from_pipeline(
    "+proj=pipeline +step +proj=unitconvert +xy_in=deg +xy_out=rad "
    f"+step +proj=vgridshift +grids={GRID} +multiplier=1 "
    "+step +proj=unitconvert +xy_in=rad +xy_out=deg")
TO_ECEF = Transformer.from_crs("EPSG:4979", "EPSG:4978", always_xy=True)
TO_GEO = Transformer.from_crs("EPSG:4978", "EPSG:4979", always_xy=True)
WGS84_A, WGS84_INV_F = 6378137.0, 298.257223563
E2 = (1 / WGS84_INV_F) * (2 - 1 / WGS84_INV_F)


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return h.hexdigest()


class Dem:
    """GLO-30 posts at whole arc-seconds; bicubic Catmull-Rom between them."""

    def __init__(self, path):
        with rasterio.open(path) as ds:
            assert ds.tags().get("AREA_OR_POINT") == "Point", "expected pixel-is-point"
            t = ds.transform
            self.lon0 = t.c + 0.5 * t.a   # centre of column 0 (whole arc-second)
            self.lat0 = t.f + 0.5 * t.e   # centre of row 0
            self.step = t.a
            assert abs(t.a + t.e) < 1e-15
            self.h = ds.read(1).astype(np.float64)

    def orthometric(self, lat, lon):
        lat, lon = np.asarray(lat, float), np.asarray(lon, float)
        fr = (self.lat0 - lat) / self.step
        fc = (lon - self.lon0) / self.step
        r0, c0 = np.floor(fr).astype(int), np.floor(fc).astype(int)
        tr, tc = fr - r0, fc - c0

        def w(t):
            t2, t3 = t * t, t * t * t
            return [0.5 * (-t3 + 2 * t2 - t), 0.5 * (3 * t3 - 5 * t2 + 2),
                    0.5 * (-3 * t3 + 4 * t2 + t), 0.5 * (t3 - t2)]

        wr, wc = w(tr), w(tc)
        out = np.zeros_like(fr)
        for a in range(4):
            row = np.zeros_like(fr)
            for b in range(4):
                row += wc[b] * self.h[r0 - 1 + a, c0 - 1 + b]
            out += wr[a] * row
        return out

    def ellipsoidal(self, lat, lon):
        return self.orthometric(lat, lon) + geoid_n(lat, lon)


def geoid_n(lat, lon):
    lat, lon = np.atleast_1d(np.asarray(lat, float)), np.atleast_1d(np.asarray(lon, float))
    _, _, n = N_TF.transform(lon, lat, np.zeros_like(lat))
    n = np.asarray(n)
    assert np.all(np.isfinite(n)) and np.all(np.abs(n) < 200), "geoid grid missing"
    return n


def ecef(lat, lon, h):
    x, y, z = TO_ECEF.transform(np.asarray(lon, float), np.asarray(lat, float), np.asarray(h, float))
    return np.stack([np.asarray(x), np.asarray(y), np.asarray(z)], axis=-1)


def enu(lat, lon):
    la, lo = math.radians(lat), math.radians(lon)
    e = np.array([-math.sin(lo), math.cos(lo), 0.0])
    u = np.array([math.cos(la) * math.cos(lo), math.cos(la) * math.sin(lo), math.sin(la)])
    return e, np.cross(u, e), u


def meridian_radius(lat_deg):
    s = math.sin(math.radians(lat_deg))
    return WGS84_A * (1 - E2) / (1 - E2 * s * s) ** 1.5


def fmt_lat(x):
    return f"{x:.10f}"


def fmt_h(x):
    return f"{x:.4f}"


def inline_key(t, lat, lon, h, heading, pitch):
    return (f"  {{ t = {t:.2f}, position = [{fmt_lat(lat)}, {fmt_lat(lon)}, {fmt_h(h)}], "
            f"heading_deg = {heading:.10f}, pitch_deg = {pitch:.10f}, roll_deg = 0.0, fov_y_deg = 60.0 }},")


def orbit_key(t, tgt, rng, heading, pitch):
    return (f"  {{ t = {t:.2f}, target = [{fmt_lat(tgt[0])}, {fmt_lat(tgt[1])}, {fmt_h(tgt[2])}], "
            f"range_m = {rng:.4f}, heading_deg = {heading:.10f}, pitch_deg = {pitch:.10f}, "
            f"roll_deg = 0.0, fov_y_deg = 60.0 }},")


def segment(kind, name, keys, velocity_break=False):
    vb = "velocity_break = true\n" if velocity_break else ""
    return f'[[segment]]\nkind = "{kind}"\nname = "{name}"\n{vb}key = [\n' + "\n".join(keys) + "\n]\n"


def bake(dem):
    # Along-track grid at the camera's height (meridian arc, heading 180).
    s = np.arange(-1500.0, 6500.0 + FINE, FINE)
    lat = np.empty_like(s)
    i0 = int(round(1500.0 / FINE))
    h_guess = 1400.0
    lat[i0] = S_LAT
    for i in range(i0 + 1, len(s)):
        lat[i] = lat[i - 1] - math.degrees(FINE / (meridian_radius(lat[i - 1]) + h_guess))
    for i in range(i0 - 1, -1, -1):
        lat[i] = lat[i + 1] + math.degrees(FINE / (meridian_radius(lat[i + 1]) + h_guess))
    lon = np.full_like(s, S_LON)
    terr = dem.ellipsoidal(lat, lon)
    terr_h = dem.orthometric(lat, lon)
    smooth = gaussian_filter1d(terr, SIGMA_M / FINE, mode="nearest")
    z = smooth + AGL
    agl = z - terr
    p = ecef(lat, lon, z)
    dl = np.r_[0.0, np.linalg.norm(np.diff(p, axis=0), axis=1)]
    ell = np.cumsum(dl)
    # dt = dl / (R_max * AGL): speed = R_max * AGL, so v/d = R_max.
    t = cumulative_trapezoid(1.0 / (R_MAX * agl), ell, initial=0.0)
    t -= t[i0]

    def at_t(tq):
        return np.interp(tq, t, s)

    def at_s(sq, arr):
        return np.interp(sq, s, arr)

    t0 = T_WARM + T_APPROACH
    n_keys = int(round(T_STRESS / KEY_DT))
    tk = np.arange(n_keys + 1) * KEY_DT
    sk = at_t(tk)
    stress = [(t0 + tk[k], at_s(sk[k], lat), S_LON, at_s(sk[k], z)) for k in range(n_keys + 1)]
    s_end = sk[-1]
    track = (sk[0], s_end)
    inside = (s >= sk[0]) & (s <= s_end)

    # Stress start S, its view ray, and where it meets the terrain (orbit pivot T).
    S = ecef(S_LAT, S_LON, stress[0][3])
    e, n, u = enu(S_LAT, S_LON)
    pi = math.radians(-15.0)
    d = -n * math.cos(pi) + u * math.sin(pi)     # heading 180
    r = 0.0
    while True:
        r += 0.5
        q = S + d * r
        lo, la, hq = TO_GEO.transform(q[0], q[1], q[2])
        if hq <= dem.ellipsoidal(la, lo)[0]:
            break
    lo_hi = (r - 0.5, r)
    for _ in range(40):  # bisection to 1e-9 m
        mid = 0.5 * (lo_hi[0] + lo_hi[1])
        q = S + d * mid
        lo, la, hq = TO_GEO.transform(q[0], q[1], q[2])
        lo_hi = (mid, lo_hi[1]) if hq > dem.ellipsoidal(la, lo)[0] else (lo_hi[0], mid)
    T = S + d * lo_hi[1]
    t_lon, t_lat, t_h = TO_GEO.transform(T[0], T[1], T[2])
    tgt = (round(t_lat, 10), round(t_lon, 10), round(t_h, 4))
    T = ecef(tgt[0], tgt[1], tgt[2])
    dvec = S - T
    r_end = float(np.linalg.norm(dvec))
    dirv = -dvec / r_end
    e, n, u = enu(tgt[0], tgt[1])
    pitch_t = math.degrees(math.asin(float(dirv @ u)))
    heading_t = math.degrees(math.atan2(float(dirv @ e), float(dirv @ n)))

    warm = [orbit_key(tt, tgt, 30_000.0, heading_t, -90.0) for tt in (0.0, T_WARM)]
    approach = [orbit_key(T_WARM, tgt, 30_000.0, heading_t, -90.0),
                orbit_key(t0, tgt, r_end, heading_t, pitch_t)]
    fly = [inline_key(tt, la, lo, hh, 180.0, -15.0) for tt, la, lo, hh in stress]

    # Exit: S1's exit over terrain blending from smoothed to raw as AGL falls.
    rv = EXIT_V_END / V
    ex = []
    raw_plus = terr  # ellipsoidal terrain
    for i in range(31):
        tau = i * 0.1
        ds = V * T_EXIT / -math.log(rv) * (1.0 - rv ** (tau / T_EXIT))
        a = AGL * (EXIT_AGL_END / AGL) ** (tau / T_EXIT)
        w = a / AGL
        se = s_end + ds
        hh = w * at_s(se, smooth) + (1 - w) * at_s(se, raw_plus) + a
        la = at_s(se, lat)
        if i == 0:
            la, hh = stress[-1][1], stress[-1][3]
        ex.append(inline_key(t0 + T_STRESS + tau, la, S_LON, hh, 180.0, -15.0))
    exit_end_s = s_end + V * T_EXIT / -math.log(rv) * (1.0 - rv)

    terr_track = terr_h[inside]
    report = {
        "schema": "stw.bake/0",
        "path": "stress-1000mph-100m",
        "source": {"dem": str(TILE.relative_to(STW)), "dem_sha256": sha256(TILE),
                   "geoid_grid": GRID, "geoid_sha256": sha256(STW / "proj" / GRID),
                   "interpolant": "bicubic Catmull-Rom (a = -0.5) on pixel-is-point posts"},
        "start": [S_LAT, S_LON], "heading_deg": 180.0, "pitch_deg": -15.0,
        "terrain_orthometric_m": {"min": float(terr_track.min()), "max": float(terr_track.max()),
                                   "spec_band": TERRAIN_RANGE,
                                   "inside_band": bool(terr_track.min() >= TERRAIN_RANGE[0]
                                                       and terr_track.max() <= TERRAIN_RANGE[1])},
        "geoid_n_m": {"min": float(geoid_n(lat[inside], lon[inside]).min()),
                      "max": float(geoid_n(lat[inside], lon[inside]).max())},
        "sigma_m": SIGMA_M, "key_dt_s": KEY_DT, "r_max": R_MAX,
        "track_m": float(s_end - sk[0]), "exit_end_lat": float(at_s(exit_end_s, lat)),
        "agl_at_fine_samples_m": {"min": float(agl[inside].min()), "max": float(agl[inside].max())},
        "speed_m_s_from_bake": {"min": float(R_MAX * agl[inside].min()), "max": float(R_MAX * agl[inside].max())},
        "pivot": {"target": tgt, "range_m": r_end, "heading_deg": heading_t, "pitch_deg": pitch_t},
        "track_s_range_m": track,
    }
    desc = (f"Bench stress path over Copernicus GLO-30 (flight-camera-0004): 3 s hover 30 km up (warm), "
            f"10 s log-rate orbit approach, 10 s at v/d = {R_MAX} /s (speed = R_max x AGL, mean 447 m/s) "
            f"about 100 m above the terrain low-passed with sigma {SIGMA_M:.0f} m, heading south, pitch -15 deg, "
            f"then S1's 3 s exit to 2 m AGL. Start 40.700 N 111.960 W. Heights are WGS84 ellipsoidal "
            f"(GLO-30 EGM2008 heights plus N). Generated by bench/tools/bake_stress_path.py.")
    text = ("# Generated by bench/tools/bake_stress_path.py; edit that, not this.\n"
            f'format = "stw.path/1"\nname = "stress-1000mph-100m"\nplanet = "wgs84"\n'
            f'description = "{desc}"\n\n'
            + segment("orbit", "warm", warm) + "\n"
            + segment("orbit", "approach", approach, velocity_break=True) + "\n"
            + segment("fly", "stress", fly, velocity_break=True) + "\n"
            + segment("fly", "exit", ex, velocity_break=True))
    return text, report


def write_corridor(dem):
    """Raw GLO-30 posts around the track for the engine-side AGL check."""
    lat_top, lat_bot, lon_l, lon_r = 40.715, 40.640, -111.980, -111.940
    r0 = int(round((dem.lat0 - lat_top) / dem.step))
    r1 = int(round((dem.lat0 - lat_bot) / dem.step))
    c0 = int(round((lon_l - dem.lon0) / dem.step))
    c1 = int(round((lon_r - dem.lon0) / dem.step))
    posts = dem.h[r0:r1 + 1, c0:c1 + 1].astype("<f4")
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    raw = OUT_DIR / "glo30_corridor.f32"
    raw.write_bytes(posts.tobytes())
    meta = {"schema": "stw.dem_window/0", "source": str(TILE.relative_to(STW)), "source_sha256": sha256(TILE),
            "rows": posts.shape[0], "cols": posts.shape[1],
            "lat_first_row_deg": dem.lat0 - r0 * dem.step, "lon_first_col_deg": dem.lon0 + c0 * dem.step,
            "step_deg": dem.step, "heights": "EGM2008 orthometric, metres, f32 LE, row-major from north",
            "sha256": sha256(raw)}
    (OUT_DIR / "glo30_corridor.json").write_text(json.dumps(meta, indent=1) + "\n")
    return meta


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=str(REPO / "bench/paths/stress-1000mph-100m-glo30.path.toml"))
    ap.add_argument("--check", action="store_true", help="bake twice and compare bytes")
    args = ap.parse_args()
    dem = Dem(TILE)
    text, report = bake(dem)
    if args.check:
        text2, _ = bake(Dem(TILE))
        same = text == text2
        print("deterministic:", same, hashlib.sha256(text.encode()).hexdigest())
        if not same:
            sys.exit(1)
    Path(args.out).parent.mkdir(parents=True, exist_ok=True)
    Path(args.out).write_text(text)
    meta = write_corridor(dem)
    report["path_sha256"] = hashlib.sha256(text.encode()).hexdigest()
    report["corridor"] = meta
    (OUT_DIR / "bake_report.json").write_text(json.dumps(report, indent=1) + "\n")
    print(json.dumps(report, indent=1))


if __name__ == "__main__":
    main()
