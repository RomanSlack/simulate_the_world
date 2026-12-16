"""Independent path radiance for a bench/mountains view from libRadtran, against the engine's
(trees-conifer-0031 follow-up: is the engine's haze or the photo's encoding behind the dark end).

Per distance bin of the scored region: the median pixel direction (pose: heading, pitch, vertical
fov, roll 0) and the median distance; the sky band score.py exposure-matches on likewise. libRadtran
(lighting-gi's vv014_path_lrt.py setup: afglms cut at the view's ground, OPAC continental clean scaled
to the view's photo-day aod550, Kurucz 5 nm, crs, DISORT 16 streams pseudospherical, Lambertian 0.10,
NOAA sun) gives L_path = L(eye, dir) - T L(B, dir) over L_sky(band). The engine's own ratio comes from
a STW_STAND_DEBUG=12 render (stand black: path radiance only) over its beauty render's sky band, both
decoded with the inverse of the Valley View profile's DoRF digital median response (linear radiance),
and also with sRGB (what score.py and dark_object.py use).

  nice -n 19 python3 bench/mountains/lrt_path.py VIEW BEAUTY DEBUG11 DEBUG12      (CPU only, cached)
"""
import json
import math
import os
import sys
import tempfile
from datetime import datetime, timezone
from pathlib import Path

import numpy as np
from PIL import Image
from scipy import ndimage

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
sys.path[:0] = [str(HERE), str(REPO / "layers/atmosphere/tools/reference"), str(REPO / "layers/lighting-gi/tools")]
import score  # noqa: E402
import libradtran_ref as lr  # noqa: E402
import vv014_path_lrt as vp  # noqa: E402  (noaa_sun, parse_rad, b_height)

view, beauty, dbg11, dbg12 = sys.argv[1:5]
V = json.loads((HERE / "views.json").read_text())[view]
V["photo_path"] = str(score.DATA / V["photo"])
P = V["pose"]
ph = np.asarray(Image.open(V["photo_path"]).convert("RGB")).astype(np.float64)
H, W = ph.shape[:2]
M, sky, wires = score.region(V, ph)
dist = np.load(score.DATA / "derived/bench/mountains" / f"{view}_dist.npy").astype(np.float64)
M &= ~ndimage.binary_dilation(~np.isfinite(dist), iterations=3)
band = ndimage.binary_dilation(M, structure=np.ones((121, 1))) & ~M & sky & ~np.isfinite(dist) & ~wires
LUM = np.array([0.2126, 0.7152, 0.0722])

# pixel -> (elevation, azimuth) in degrees, pinhole with roll 0
f_px = (H / 2) / math.tan(math.radians(P["fov_v_deg"] / 2))
p = math.radians(P["pitch"])


def direction(r, c):
    x, y = c - W / 2, H / 2 - r
    ry = y * math.cos(p) + f_px * math.sin(p)
    rz = -y * math.sin(p) + f_px * math.cos(p)
    return math.degrees(math.atan2(ry, math.hypot(x, rz))), (P["heading_true"] + math.degrees(math.atan2(x, rz))) % 360


def load(path):
    return np.asarray(Image.open(path).convert("RGB").resize((W, H), Image.LANCZOS)).astype(np.float64) / 255


def dorf_inv(y):  # camera-optics CameraResponse::DorfDigitalMedian, inverted (up to the exposure scale)
    n, k = 1.0976, 0.2343
    a = np.clip(y / (1 + k ** n), 1e-6, 1 - 1e-6)
    return k * (a / (1 - a)) ** (1 / n)


rb, r11, r12 = load(beauty), load(dbg11), load(dbg12)
stand = (np.abs(r11 - rb).max(-1) > 40 / 255) & M  # debug 11 recoloured it: a stand pixel (non-stand pixels keep the beauty colour)
km = dist / 1000
edges = [0.5, 1, 1.5, 2, 2.5, 3, 3.5, 4, 5, 6, 8, 10, 12, 14, 16, 20, 25, 30]
bins = []
for lo, hi in zip(edges[:-1], edges[1:]):
    m = M & (km >= lo) & (km < hi)
    if m.sum() < 2000:
        continue
    rr, cc = np.nonzero(m)
    el, az = direction(np.median(rr), np.median(cc))
    if el < 0.3:
        print(f"  {lo}-{hi} km: median elevation {el:.2f} deg, skipped (target at or below the eye)")
        continue
    bins.append({"km": [lo, hi], "share": float(m.sum() / M.sum()), "d_km": float(np.median(km[m])), "el": el, "az": az, "mask": m})
rr, cc = np.nonzero(band)
band_el, band_az = direction(np.median(rr), np.median(cc))

# engine ratios (stand pixels whose debug-12 value is at most the beauty's)
out = {"view": view, "sky_band_el_az": [band_el, band_az], "bins": []}
for dec, f in (("dorf", dorf_inv), ("srgb", lambda y: score.srgb_to_lin(255 * y))):
    yb, yd = f(rb) @ LUM, f(r12) @ LUM
    sb = np.median(yb[band])
    for b in bins:
        ms = b["mask"] & stand & (yd <= 1.02 * yb)
        b[f"engine_{dec}"] = float(np.median(yd[ms]) / sb) if ms.sum() > 500 else float("nan")

# libRadtran
t = datetime.fromisoformat(V["utc"]).replace(tzinfo=timezone.utc)
sun_el, _, sun_az = vp.noaa_sun(t, P["lat"], P["lon"])
ground = P["z_ground"] / 1000 if "z_ground" in P else None
assert ground, "pose has no z_ground"
aod = V.get("aod550", 0.05)
lr.WORK = Path(os.environ.get("STW_DATA", "/data/stw")) / f"refs/valley-view/lrt/{view}_path"
lr.SITE_ALT_KM, lr.AOD550, lr.ALBEDO = ground, aod, 0.10
lr.WORK.mkdir(parents=True, exist_ok=True)
if not (lr.WORK / "afglms_cut_1300m.dat").exists():
    lr.prep()  # its fixed file name; the cut is at SITE_ALT_KM
eye = round(P["hag"] / 1000, 6)
levels = sorted({eye} | {round(eye + vp.b_height(b["d_km"], b["el"]), 6) for b in bins})
els = sorted({round(band_el, 4)} | {round(b["el"], 4) for b in bins}, reverse=True)  # umu ascending
umu = [-math.sin(math.radians(e)) for e in els]


def rel(az):
    return round(abs(((az - sun_az + 180) % 360) - 180), 3)


phis = sorted({rel(band_az)} | {rel(b["az"]) for b in bins})
geo = [f"sza {90 - sun_el:.6f}", "phi0 0"]
lv = "zout " + " ".join(f"{z:.6f}" for z in levels)
cases = {"rad16": geo + ["umu " + " ".join(f"{u:.8f}" for u in umu), "phi " + " ".join(f"{x:.3f}" for x in phis), lv,
                         "rte_solver disort", "pseudospherical", "number_of_streams 16"],
         "trans": ["sza 0", lv, "rte_solver disort", "number_of_streams 16", "deltam off", "output_user lambda zout edir"]}
key = json.dumps([sun_el, sun_az, aod, ground, levels, els, phis])
res = {}
for name, extra in cases.items():
    dst = lr.WORK / f"{name}.json"
    if dst.exists() and json.loads(dst.read_text())["key"] == key:
        res[name] = json.loads(dst.read_text())
        continue
    with tempfile.TemporaryDirectory(dir=lr.WORK) as tmp:
        inp, o = lr.run_uvspec(lr.common_lines(True) + extra, tmp)
    if name == "trans":
        rows = np.array([[float(x) for x in l.split()] for l in o.splitlines() if l.strip()])
        r = {"edir": rows[:, 2].reshape(len(lr.WL), len(levels)).tolist()}
    else:
        r = {"radiance": vp.parse_rad(o, len(levels), len(umu), len(phis))[2].tolist()}
    r.update({"key": key, "uvspec_input": inp})
    dst.write_text(json.dumps(r))
    res[name] = r
rad = np.array(res["rad16"]["radiance"])  # wl, level, umu, phi
tr = np.array(res["trans"]["edir"])
ia = levels.index(eye)
dtau = np.log(tr / tr[:, [ia]])
Y = lambda s: float(lr.to_rgb(s)[0][1])  # noqa: E731
L_band = Y(rad[:, ia, els.index(round(band_el, 4)), phis.index(rel(band_az))])
print(f"{view}: sun el {sun_el:.2f} az {sun_az:.1f}; ground {ground * 1e3:.0f} m; aod550 {aod}; sky band el {band_el:.2f} az {band_az:.1f}")
print("  d km (median)  share   el     az    T550   lrt path/band   engine path/band (DoRF-linear, sRGB-decoded)")
for b in bins:
    u, f = els.index(round(b["el"], 4)), phis.index(rel(b["az"]))
    ib = levels.index(round(eye + vp.b_height(b["d_km"], b["el"]), 6))
    tt = np.exp(-dtau[:, ib] / math.sin(math.radians(b["el"])))
    lp = Y(rad[:, ia, u, f] - tt * rad[:, ib, u, f])
    b["lrt"] = lp / L_band
    t550 = float(tt[list(lr.WL).index(550)])
    print(f"  {b['km'][0]:4.1f}-{b['km'][1]:4.1f} ({b['d_km']:5.2f})  {b['share']:4.2f}  {b['el']:5.2f}  {b['az']:5.1f}  {t550:.3f}"
          f"  {b['lrt']:13.4f}   {b['engine_dorf']:.4f}  {b['engine_srgb']:.4f}")
    out["bins"].append({k: v for k, v in b.items() if k != "mask"} | {"t550": t550})
(lr.WORK / "path_vs_engine.json").write_text(json.dumps(out, indent=1))
