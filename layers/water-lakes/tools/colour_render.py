"""`lakes.colour_err` on the live render (water-lakes-0009).

For each lake, nadir stills of open water from 3 km (fov 10 deg, so the view is within 5 deg
of nadir as Landsat and Sentinel-2 are), 21 June 18:00 UTC (the overpass hour), fixed camera
(--exif 8,0.0025,100, --wb d65) so exposure and white balance cannot hide an error:
  model           the engine's water (placeholder wind 4 m/s from the NW)
  model_calm      the same at 1 m/s (STW_LAKES_WIND), nearly no glint: the body colour
  ref x s         STW_LAKES_DEBUG=2: the water painted as a Lambertian surface of the
                  measured reflectance times s (0.8, 1.0, 1.25), same irradiance
Every arm goes through the same atmosphere, exposure and tone curve, so the display code of
the model arm, interpolated between the reference arms, gives the ratio of the model's total
surface-leaving radiance to the measured one per channel: error = |ratio - 1|. The reference
is the satellite's surface reflectance, which keeps the reflected sky (L2 SR / HLS do not
remove it), and so does the model arm: the comparison is like for like.

References (R, G, B = OLI B4, B3, B2 Rrs, 1/sr):
  utah_2023   HLS June 2023 over the open-water box (held out from the fit)
  gsl_clear   Landsat June 2015 + 2021 at natural salinity (the fit's training scenes)
  gsl_june    all 9 Landsat June scenes at natural salinity (the metric's definition)

Run on the GPU machine from the repo root (each engine run is one shared GPU lock hold):
  python3 layers/water-lakes/tools/colour_render.py render OUT
  python3 layers/water-lakes/tools/colour_render.py score OUT
"""
import json
import os
import subprocess
import sys

import numpy as np

VIEWS = {"utah": (40.22, -111.81), "gsl": (41.03, -112.50)}
REFS = {
    "utah_2023": ("utah", [0.03546, 0.05418, 0.0346]),
    "gsl_clear": ("gsl", [0.00394, 0.0185, 0.01314]),
    "gsl_june": ("gsl", [0.01039, 0.02498, 0.01411]),
}
SCALES = (0.8, 1.0, 1.25)
# Extra model arms, "name=E,N[,surfactant[,mss_scale]];..." (wind in m/s as the vector it
# blows toward), e.g. the June overpass-hour climatology of wind_june.json (water-lakes-0005).
EXTRA_ARMS = dict(a.split("=") for a in os.environ.get("ARMS", "").split(";") if "=" in a)


def arm_env(spec):
    v = spec.split(",")
    env = {"STW_LAKES_WIND": f"{v[0]},{v[1]}"}
    if len(v) > 2:
        env["STW_LAKES_SURFACTANT"] = v[2]
    if len(v) > 3:
        env["STW_LAKES_MSS_SCALE"] = v[3]
    return env
STW = os.path.join(os.environ.get("CARGO_TARGET_DIR", "target"), "release", "stw")


def run(out, name, view, env):
    d = os.path.join(out, name)
    if os.path.exists(os.path.join(d, "shot-00000.ppm")):
        return
    lat, lon = VIEWS[view]
    cmd = ["tools/gpu-lock", "--shared", "timeout", "240", STW, "--headless", "--no-hud", "--size", "480x480",
           "--utc", "2026-06-21T18:00", "--stand", f"{lat},{lon},0,-90", "--eye", "3000", "--fov", "10",
           "--exif", "8,0.0025,100", "--wb", "d65", "--warm", "40", "--shots", "0", "--shots-dir", d]
    subprocess.run(cmd, env={**os.environ, **env}, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    print("rendered", name, flush=True)


def render(out):
    for v in VIEWS:
        run(out, f"{v}_model", v, {})
        run(out, f"{v}_model_calm", v, {"STW_LAKES_WIND": "0.7,-0.7"})
        for arm, w in EXTRA_ARMS.items():
            run(out, f"{v}_{arm}", v, arm_env(w))
    for r, (v, rgb) in REFS.items():
        for s in SCALES:
            run(out, f"{r}_x{s}", v, {"STW_LAKES_DEBUG": "2", "STW_LAKES_REF": ",".join(map(str, rgb + [s]))})


def mean_code(out, name):
    from PIL import Image
    a = np.asarray(Image.open(os.path.join(out, name, "shot-00000.ppm")), np.float64)
    h, w, _ = a.shape
    return a[h // 4:3 * h // 4, w // 4:3 * w // 4].reshape(-1, 3).mean(axis=0)


def score(out):
    res = {}
    for (r, (v, rgb)), arm in [(x, a) for x in REFS.items() for a in ("model", "model_calm", *EXTRA_ARMS)]:
        m = mean_code(out, f"{v}_{arm}")
        refs = np.array([mean_code(out, f"{r}_x{s}") for s in SCALES])
        ratio = []
        for c in range(3):
            y, x = refs[:, c], np.array(SCALES)
            # piecewise linear in code, extrapolated from the end segments
            i = 0 if m[c] < y[1] else 1
            ratio.append(float(x[i] + (m[c] - y[i]) * (x[i + 1] - x[i]) / max(y[i + 1] - y[i], 1e-6)))
        err = [abs(q - 1) for q in ratio]
        res[f"{r}/{arm}"] = {"model_code_rgb": [round(float(q), 1) for q in m], "ref_code_rgb": [round(float(q), 1) for q in refs[1]],
                  "ratio_model_over_ref_rgb": [round(q, 3) for q in ratio], "err_rgb": [round(q, 3) for q in err],
                  "pass": all(e <= 0.25 for e in err), "reference_rrs_rgb": rgb}
    json.dump(res, open(os.path.join(out, "colour_render.json"), "w"), indent=1)
    print(json.dumps(res, indent=1))


if __name__ == "__main__":
    {"render": render, "score": score}[sys.argv[1]](sys.argv[2])
