#!/usr/bin/env python3
"""camera-optics-0010: is the photos' bluer sky our atmosphere or their cameras?

Sky colour relative to the light on a sunlit grey card (what a camera's and the engine's
auto white balance both neutralise), as linear Rec.709 B/G and R/G, by elevation in the
middle of each photo-matched view. Three sources:
  - libRadtran DISORT (16 streams, pseudospherical), Rayleigh only and with OPAC continental
    clean at the day's AOD (AERONET NEON_ONAQ), setup of layers/atmosphere/tools/reference;
  - the engine frame (inverted with frame_to_radiance, then times its own AWB gains);
  - the photo, linearised with the DoRF median curve and, as a bound, with plain sRGB.

    nice -n 19 python3 -I sky_color_lrt.py run        # uvspec cases (resumable)
    python3 -I sky_color_lrt.py report ENGINE_DIR     # needs <view>_auto.png/.stats.jsonl
"""
import json
import math
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor
from datetime import datetime, timezone
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parents[2] / "layers/atmosphere/tools/reference"))
import libradtran_ref as lr  # noqa: E402
from frame_to_radiance import inv_dorf, srgb_to_lin  # noqa: E402

ROOT = Path(lr.WORK).parents[1] / "derived/camera-optics/sky_color_lrt"
PHOTOS = Path(lr.WORK).parent / "valley-view/photos"
ALBEDO = 0.15
ELEV = [3.0, 6.0, 10.0, 15.0, 20.0, 25.0]
# view: lat, lon, ground km, utc, view az, pitch, vertical fov, rows of the photo, day AOD550 (AERONET NEON_ONAQ daily L2)
VIEWS = {
    "vv003": (40.5235, -111.98, 1.37, datetime(2016, 6, 20, 19, 38, tzinfo=timezone.utc), 84.0, 3.0, 31.0, 0.039),
    "vv010": (40.532, -111.891, 1.37, datetime(2016, 6, 20, 16, 48, tzinfo=timezone.utc), 110.0, 8.0, 39.7, 0.039),
    "vv002": (40.606, -111.944, 1.33, datetime(2015, 7, 5, 23, 35, tzinfo=timezone.utc), 88.0, 0.0, 39.3, 0.045),
    # 2008: no AERONET site; ONAQ June-July median 2015-2025 (0.068)
    "vv014": (40.684627, -111.79797, 1.508, datetime(2008, 6, 12, 0, 52, tzinfo=timezone.utc), 145.627, 14.637, 16.342, 0.068),
}


def noaa_sun(t, lat, lon):
    """NOAA solar position (spreadsheet formulas, as layers/lighting-gi/tools/vv014_path_lrt.py):
    elevation (geometric) and azimuth from north, degrees."""
    jd = t.timestamp() / 86400.0 + 2440587.5
    jc = (jd - 2451545.0) / 36525.0
    l0 = (280.46646 + jc * (36000.76983 + jc * 0.0003032)) % 360
    m = 357.52911 + jc * (35999.05029 - 0.0001537 * jc)
    e = 0.016708634 - jc * (0.000042037 + 0.0000001267 * jc)
    mr = math.radians(m)
    c = math.sin(mr) * (1.914602 - jc * (0.004817 + 0.000014 * jc)) + math.sin(2 * mr) * (0.019993 - 0.000101 * jc) + math.sin(3 * mr) * 0.000289
    app = l0 + c - 0.00569 - 0.00478 * math.sin(math.radians(125.04 - 1934.136 * jc))
    eps = 23 + (26 + (21.448 - jc * (46.815 + jc * (0.00059 - jc * 0.001813))) / 60) / 60 + 0.00256 * math.cos(math.radians(125.04 - 1934.136 * jc))
    decl = math.degrees(math.asin(math.sin(math.radians(eps)) * math.sin(math.radians(app))))
    y = math.tan(math.radians(eps / 2)) ** 2
    l0r = math.radians(l0)
    eot = 4 * math.degrees(y * math.sin(2 * l0r) - 2 * e * math.sin(mr) + 4 * e * y * math.sin(mr) * math.cos(2 * l0r)
                           - 0.5 * y * y * math.sin(4 * l0r) - 1.25 * e * e * math.sin(2 * mr))
    tst = (t.hour * 60 + t.minute + t.second / 60 + eot + 4 * lon) % 1440
    ha = tst / 4 - 180 if tst / 4 >= 0 else tst / 4 + 180
    latr, dr, har = math.radians(lat), math.radians(decl), math.radians(ha)
    cz = math.sin(latr) * math.sin(dr) + math.cos(latr) * math.cos(dr) * math.cos(har)
    zen = math.degrees(math.acos(max(-1, min(1, cz))))
    az = math.degrees(math.acos(max(-1, min(1, (math.sin(latr) * cz - math.sin(dr)) / (math.cos(latr) * math.sin(math.radians(zen)))))))
    az = (az + 180) % 360 if ha > 0 else (540 - az) % 360
    return 90 - zen, az


def setup(alt_km, aod):
    w = ROOT / f"alt{alt_km:.3f}_aod{aod:.3f}"
    lr.WORK, lr.SITE_ALT_KM, lr.AOD550, lr.ALBEDO = w, alt_km, max(aod, 1e-4), ALBEDO
    if not (w / "continental_clean_site.dat").exists():
        lr.prep()
    return w


def case(arg):
    view, aero = arg
    lat, lon, alt, t, vaz, _, _, aod = VIEWS[view]
    dst = ROOT / f"{view}_{aero}.json"
    if dst.exists():
        return view, aero, "cached"
    w = setup(alt, aod)
    el, saz = noaa_sun(t, lat, lon)
    lines = lr.common_lines(True)
    if aero == "rayleigh":
        lines = [l for l in lines if not l.startswith("aerosol")]
    umu = sorted(-math.sin(math.radians(e)) for e in ELEV)
    lines += [f"sza {90 - el:.5f}", "phi0 0", "umu " + " ".join(f"{u:.8f}" for u in umu), f"phi {(vaz - saz) % 360:.4f}",
              "zout 0.002", "rte_solver disort", "number_of_streams 16", "pseudospherical"]
    with tempfile.TemporaryDirectory(dir=w) as tmp:
        _, out = lr.run_uvspec(lines, tmp)
    rows = [l.split() for l in out.splitlines() if l.strip()]
    per = 2 + len(umu)
    eg, rad = [], []
    for i in range(len(lr.WL)):
        h = [float(x) for x in rows[i * per]]
        eg.append(h[1] + h[2])  # global horizontal: direct + diffuse down
        rad.append([float(rows[i * per + 2 + u][2]) for u in range(len(umu))])
    rad = np.array(rad)[:, ::-1]  # wl, elevation ascending (umu ascending = elevation descending)
    _, e_rgb = lr.to_rgb(np.array(eg))
    _, s_rgb = lr.to_rgb(rad.T)
    res = {"view": view, "aerosol": aero, "aod550": 0.0 if aero == "rayleigh" else aod, "sun_el": el, "sun_az": saz,
           "elev": ELEV, "sky_rgb": s_rgb.tolist(), "grey_light_rgb": e_rgb.tolist()}
    dst.write_text(json.dumps(res))
    return view, aero, "done"


def bg(rgb, light):
    x = np.asarray(rgb) / np.asarray(light)  # white-balanced to the grey-card light
    return x[..., 2] / x[..., 1], x[..., 0] / x[..., 1]


def image_rows(view, img, el):
    """Mean of sky-like pixels within +-1 deg of elevation el, middle 40% of the width."""
    _, _, _, _, _, pitch, fov, _ = VIEWS[view]
    H, W = img.shape[:2]
    f = (H / 2) / math.tan(math.radians(fov / 2))
    r = H / 2 - f * math.tan(math.radians(el - pitch))
    dr = f * math.radians(1.0)
    r0, r1 = int(max(0, r - dr)), int(min(H, r + dr))
    if r1 - r0 < 2 or r0 >= H:
        return None
    s = img[r0:r1, int(0.3 * W):int(0.7 * W)].reshape(-1, 3)
    sky = (s[:, 2] > s[:, 1]) & (s[:, 1] > s[:, 0] * 0.9) & (s.mean(1) > 0.25)
    return s[sky].mean(0) if sky.mean() > 0.5 else None


def report(engine_dir):
    from PIL import Image
    out = {}
    for view in VIEWS:
        lrt = {a: json.loads((ROOT / f"{view}_{a}.json").read_text()) for a in ("rayleigh", "day")}
        st = [json.loads(l) for l in open(Path(engine_dir) / f"{view}_auto.stats.jsonl") if '"type":"frame"' in l][-1]
        eng = np.asarray(Image.open(Path(engine_dir) / f"{view}_auto.png").convert("RGB")).astype(float) / 255
        pho = np.asarray(Image.open(PHOTOS / f"{view}.jpg").convert("RGB")).astype(float) / 255
        print(f"== {view}: sun el {lrt['day']['sun_el']:.1f} az {lrt['day']['sun_az']:.1f}, AOD {VIEWS[view][7]}, engine wb {np.round(st['wb'], 3).tolist()}")
        print("   el   B/G: rayleigh  day-AOD  engine  photo(DoRF) photo(sRGB)   | R/G: rayleigh day engine photo(DoRF)")
        rows = []
        for i, el in enumerate(ELEV):
            ray = bg(lrt["rayleigh"]["sky_rgb"][i], lrt["rayleigh"]["grey_light_rgb"])
            day = bg(lrt["day"]["sky_rgb"][i], lrt["day"]["grey_light_rgb"])
            e = image_rows(view, eng, el)
            p = image_rows(view, pho, el)
            # engine after its AWB: inv_dorf gives c (sensor fraction, wb already applied)
            ec = inv_dorf(e) if e is not None else None
            pd = inv_dorf(np.minimum(p, 0.999)) if p is not None else None
            ps = srgb_to_lin(p) if p is not None else None
            f = lambda x, k: f"{x[k] / x[1]:.2f}" if x is not None else "  - "
            print(f"   {el:4.0f}   {ray[0]:.2f}     {day[0]:.2f}     {f(ec, 2)}    {f(pd, 2)}        {f(ps, 2)}       |  {ray[1]:.2f}  {day[1]:.2f}  {f(ec, 0)}  {f(pd, 0)}")
            rows.append({"el": el, "BG_rayleigh": float(ray[0]), "BG_day": float(day[0]),
                         "BG_engine": None if ec is None else float(ec[2] / ec[1]),
                         "BG_photo_dorf": None if pd is None else float(pd[2] / pd[1]),
                         "BG_photo_srgb": None if ps is None else float(ps[2] / ps[1]),
                         "RG_rayleigh": float(ray[1]), "RG_day": float(day[1]),
                         "RG_engine": None if ec is None else float(ec[0] / ec[1]),
                         "RG_photo_dorf": None if pd is None else float(pd[0] / pd[1])})
        out[view] = rows
    (ROOT / "report.json").write_text(json.dumps(out, indent=1))


if __name__ == "__main__":
    ROOT.mkdir(parents=True, exist_ok=True)
    if sys.argv[1] == "run":
        jobs = [(v, a) for v in VIEWS for a in ("rayleigh", "day")]
        # prep once per (alt, aod) before the pool, so workers do not race on the inputs
        for v in VIEWS:
            setup(VIEWS[v][2], VIEWS[v][7])
        with ProcessPoolExecutor(4) as ex:
            for r in ex.map(case, jobs):
                print(*r, flush=True)
    else:
        report(sys.argv[2])
