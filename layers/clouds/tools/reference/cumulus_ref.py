#!/usr/bin/env python3
"""Mitsuba 3 path-traced cumulus-box references (task clouds-0003).

    python3 cumulus_ref.py export            # cargo: S9 CPU density -> $OUT/cumulus-box.vol, hashes
    python3 cumulus_ref.py sky               # libRadtran clear-sky sun (DNI) and sky dome -> RGB emitters
    python3 cumulus_ref.py render [budget_s] # Mitsuba passes until budget_s seconds are used (resumable)
    python3 cumulus_ref.py depthtest         # truncation bias: max depth 1,000 vs 20,000 at low spp
    python3 cumulus_ref.py finish            # EXRs, noise (FLIP between seeds), manifest, gallery

`render` is meant to be called repeatedly under the GPU lock, a few minutes at a time, so
exclusive timing runs of other agents can interleave:

    while ! python3 cumulus_ref.py done; do tools/gpu-lock --shared python3 cumulus_ref.py render 240; done

Every pass (PASS_SPP samples per pixel with its own seed) is added to an accumulator on disk
the moment it finishes; a rerun continues where it stopped (AGENTS.md: save as you go).

Scene (units: km; x east, y north, z up; ground = S9's valley-floor stand-in at z = 0):
- cloud: the exported grid in the box [-4, 4] x [-4, 4] x [2, 6] km, sigma_t in 1/m (scale 1000
  for km), single-scattering albedo 0.99999, `tabphase` = Mie, gamma(alpha 7), r_eff 10 um,
  550 nm, from clouds-0002 (bench/refs/public/clouds/mie_phase.json);
- ground: Lambertian, albedo 0.3, 400 x 400 km; beyond it the envmap's lower hemisphere holds the
  clear-sky radiance of the same ground (albedo x (direct + diffuse irradiance) / pi);
- sun: `directional`, direct normal irradiance from libRadtran (atmosphere-0002 reference
  atmosphere: AFGL mid-latitude summer cut at 1.3 km, OPAC continental clean, Kurucz solar)
  at 4 km above the ground; S9's sun: elevation 35 deg, azimuth 240 deg (WSW);
- sky: `envmap` from the libRadtran clear-sky radiance dome at the ground for the same sun;
- no air between objects: the bench scene compares clouds only (aerial perspective off);
- RGB: linear Rec.709, from spectra with the CIE 1931 2 deg observer (Wyman, Sloan and Shirley
  2013 fit), Y-normalised (multiply Y by 683 for cd/m^2).
"""


import hashlib
import json
import math
import os
import subprocess
import sys
import time
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[3]
PUB = REPO / "bench/refs/public/clouds"
GALLERY = REPO / "gallery/2026-12-10"
DATA = Path(os.environ.get("STW_DATA", "/data/stw"))
OUT = DATA / "bench-refs/clouds"
WORK = DATA / "refs/clouds/cumulus"
LRT = Path(os.environ.get("STW_LIBRADTRAN", "/data/stw/tools/libradtran/libRadtran-2.0.6"))
ATMO = DATA / "refs/atmosphere"
VOL = OUT / "cumulus-box.vol"

W, H = 960, 540
FOV_Y = 60.0  # S9's vertical field of view
SPP = 2048  # per seed set; the published reference is the mean of the two sets = 4,096 spp
PASS_SPP = 32
SETS = {"a": 1_000_000, "b": 2_000_000}  # independent seed bases for the two renders per view
MAX_DEPTH = 20_000  # see depthtest; the criteria ask for at least 1,000
SSA = 0.99999
GROUND_ALBEDO = 0.3
SUN_AZ = 240.0  # deg from north, clockwise (S9)
SUN_EL = 35.0
GROUND_RES = 320  # 25 m pixels over the 8 x 8 km box
GROUND_SPP = 512  # per seed set (mean 1,024)
GROUND_SUN_EL = [30.0, 60.0]


def sun_vec(el, az=SUN_AZ):
    e, a = math.radians(el), math.radians(az)
    return np.array([math.cos(e) * math.sin(a), math.cos(e) * math.cos(a), math.sin(e)])


def az_dir(az_deg, el_deg=0.0):
    return sun_vec(el_deg, az_deg)


# Views: S9's viewpoints mapped onto the box, and the four lighting cases of the task.
_c = np.array([0.0, 0.0, 4.0])
VIEWS = {
    # S9 segment C (descent at 10 km), sun behind the camera: the camera sits on the sun's side
    "descent-sunbehind": dict(origin=(_c + 12 * az_dir(SUN_AZ))[:2].tolist() + [10.0], target=[0, 0, 4.0]),
    # side sun: camera 90 deg in azimuth from the sun, level with the cloud layer
    "side-sun": dict(origin=(14 * az_dir(SUN_AZ + 90))[:2].tolist() + [4.0], target=[0, 0, 4.0]),
    # backlit (silver lining): camera opposite the sun, looking towards it, 20 deg up
    "backlit": dict(origin=(12 * az_dir(SUN_AZ + 180))[:2].tolist() + [2.5],
                    target=((12 * az_dir(SUN_AZ + 180))[:2] + 10 * az_dir(SUN_AZ)[:2]).tolist() + [2.5 + 10 * math.tan(math.radians(20))]),
    # S9 segment F (valley floor, 1.7 m, pitch 30 deg) and the task's "from below"
    "valley-up": dict(origin=[0.0, -6.0, 0.0017], target=[0.0, -6.0 + math.cos(math.radians(30)), 0.0017 + math.sin(math.radians(30))]),
    # S9 segment D (inside the cumulus at 3.5 km), looking east along the layer
    "inside": dict(origin=[-1.0, 0.0, 3.5], target=[0.0, 0.0, 3.5]),
}


# ---- spectra -> RGB ---------------------------------------------------------------------------


def cie_xyz(wl):
    def g(x, mu, s1, s2):
        s = np.where(x < mu, s1, s2)
        return np.exp(-0.5 * ((x - mu) / s) ** 2)

    x = 1.056 * g(wl, 599.8, 37.9, 31.0) + 0.362 * g(wl, 442.0, 16.0, 26.7) - 0.065 * g(wl, 501.1, 20.4, 26.2)
    y = 0.821 * g(wl, 568.8, 46.9, 40.5) + 0.286 * g(wl, 530.9, 16.3, 31.1)
    z = 1.217 * g(wl, 437.0, 11.8, 36.0) + 0.681 * g(wl, 459.0, 26.0, 13.8)
    return np.stack([x, y, z], -1)


XYZ2RGB = np.array([[3.2406, -1.5372, -0.4986], [-0.9689, 1.8758, 0.0415], [0.0557, -0.2040, 1.0570]])


def spec_to_rgb(wl, s):
    """s[..., wl] in W m^-2 (sr^-1) nm^-1 -> linear Rec.709 RGB, Y = integral s ybar dlambda."""
    cmf = cie_xyz(np.asarray(wl, dtype=float))
    dl = np.gradient(np.asarray(wl, dtype=float))
    xyz = np.einsum("...w,wc->...c", s * dl, cmf)
    return xyz @ XYZ2RGB.T


# ---- stage: export -------------------------------------------------------------------------------


def stage_export():
    OUT.mkdir(parents=True, exist_ok=True)
    WORK.mkdir(parents=True, exist_ok=True)
    if not VOL.exists():
        env = dict(os.environ, CARGO_TARGET_DIR=str(DATA / "refs/clouds/target-export"))
        r = subprocess.run(["cargo", "run", "--release", "--", str(VOL)], cwd=HERE.parent / "cumulus-export",
                           env=env, capture_output=True, text=True, check=True)
        (WORK / "export_stats.json").write_text(r.stdout.strip())
    b = VOL.read_bytes()
    grid = np.frombuffer(b[48:], dtype="<f4")
    q = np.round(grid.astype(np.float64) / 1e-4).astype("<i4")  # spec: density quantised to 1e-4 /m
    info = dict(file=str(VOL), bytes=len(b), sha256_file=hashlib.sha256(b).hexdigest(),
                sha256_quantised_1em4_per_m=hashlib.sha256(q.tobytes()).hexdigest(),
                stats=json.loads((WORK / "export_stats.json").read_text()))
    (WORK / "export.json").write_text(json.dumps(info, indent=1))
    print(json.dumps(info, indent=1))


# ---- stage: sky (libRadtran clear sky) -------------------------------------------------------------

SKY_VZA = [float(v) for v in range(0, 90, 5)] + [89.5]
SKY_RAZ = [float(a) for a in range(0, 181, 10)]


def sky_one(el):
    f = WORK / f"sky_el{el:04.1f}.json"
    if f.exists():
        return json.loads(f.read_text())
    umu = sorted(-math.cos(math.radians(v)) for v in SKY_VZA)
    inp = "\n".join([
        f"data_files_path {LRT}/data/",
        f"atmosphere_file {ATMO}/afglms_cut_1300m.dat",
        f"source solar {ATMO}/solar_kurucz_5nm.dat per_nm",
        "wavelength 380.0 780.0",
        "mol_abs_param crs",
        "aerosol_default",
        f"aerosol_species_file {ATMO}/continental_clean_site.dat inso waso soot suso",
        f"albedo {GROUND_ALBEDO}",
        f"sza {90.0 - el}",
        "phi0 0",
        "umu " + " ".join(f"{u:.8f}" for u in umu),
        "phi " + " ".join(f"{a:.1f}" for a in SKY_RAZ),
        "zout 0.0 4.0",
        "rte_solver disort",
        "number_of_streams 16",
        "pseudospherical",
        "quiet",
    ]) + "\n"
    env = dict(os.environ, LD_LIBRARY_PATH="/data/stw/tools/libradtran/env/lib")
    p = subprocess.run([str(LRT / "bin/uvspec")], input=inp, capture_output=True, text=True, env=env, check=True)
    toks = [ln.split() for ln in p.stdout.strip().splitlines() if ln.strip()]
    nu, blocks, i = len(umu), [], 0
    while i < len(toks):
        head = [float(x) for x in toks[i]]
        uu = np.array([[float(x) for x in toks[i + 2 + k][2:]] for k in range(nu)])
        blocks.append((head, uu))
        i += 2 + nu
    wl = [b[0][0] for b in blocks[0::2]]
    mu0 = math.sin(math.radians(el))
    dni = [b[0][1] / mu0 / 1000.0 for b in blocks[1::2]]  # zout 4 km, W m^-2 nm^-1
    # sky radiance at the ground [wl][umu][raz] -> [vza][raz][wl], W m^-2 sr^-1 nm^-1
    L = np.array([b[1] for b in blocks[0::2]]) / 1000.0
    order = [umu.index(min(umu, key=lambda u: abs(u + math.cos(math.radians(v))))) for v in SKY_VZA]
    L = L[:, order, :].transpose(1, 2, 0)
    res = dict(sun_el=el, wl=wl, dni=dni, sky=L.tolist(), dni_rgb=spec_to_rgb(wl, np.array(dni)).tolist(),
               sky_rgb=spec_to_rgb(wl, L).tolist(), e_dir_ground=[b[0][1] / 1000.0 for b in blocks[0::2]],
               e_dif_ground=[b[0][2] / 1000.0 for b in blocks[0::2]])
    f.write_text(json.dumps(res))
    return res


def stage_sky():
    WORK.mkdir(parents=True, exist_ok=True)
    for el in sorted({SUN_EL, *GROUND_SUN_EL}):
        s = sky_one(el)
        print(f"sun el {el}: DNI RGB {np.round(s['dni_rgb'], 2)}, zenith sky RGB {np.round(s['sky_rgb'][0][0], 4)}")


ENV_W, ENV_H = 720, 360
ENV_TO_WORLD = np.array([[1, 0, 0, 0], [0, 0, -1, 0], [0, 1, 0, 0], [0, 0, 0, 1]], dtype=float)  # local y-up -> world z-up


def env_bitmap(sky):
    """Equirectangular map in Mitsuba's envmap convention (local y up, u = atan2(x, -z) / 2 pi,
    v = acos(y) / pi), filled by world direction through ENV_TO_WORLD."""
    rgb = np.array(sky["sky_rgb"])  # [vza][raz][3]
    u = (np.arange(ENV_W) + 0.5) / ENV_W
    v = (np.arange(ENV_H) + 0.5) / ENV_H
    phi, th = np.meshgrid(u * 2 * math.pi, v * math.pi)
    loc = np.stack([np.sin(phi) * np.sin(th), np.cos(th), -np.cos(phi) * np.sin(th)], -1)
    wd = loc @ ENV_TO_WORLD[:3, :3].T
    el = np.degrees(np.arcsin(np.clip(wd[..., 2], -1, 1)))
    az = np.degrees(np.arctan2(wd[..., 0], wd[..., 1])) % 360
    raz = np.abs((az - SUN_AZ + 180) % 360 - 180)
    vza = np.clip(90 - el, 0, 89.5)
    vi = np.interp(vza, SKY_VZA, np.arange(len(SKY_VZA)))
    ri = np.interp(raz, SKY_RAZ, np.arange(len(SKY_RAZ)))
    v0, r0 = np.floor(vi).astype(int), np.floor(ri).astype(int)
    v1, r1 = np.minimum(v0 + 1, len(SKY_VZA) - 1), np.minimum(r0 + 1, len(SKY_RAZ) - 1)
    fv, fr = (vi - v0)[..., None], (ri - r0)[..., None]
    out = (rgb[v0, r0] * (1 - fv) * (1 - fr) + rgb[v1, r0] * fv * (1 - fr) + rgb[v0, r1] * (1 - fv) * fr + rgb[v1, r1] * fv * fr)
    # below the horizon: clear-sky-lit Lambertian ground, L = albedo (E_dir + E_dif) / pi, so the
    # ground plane can stop at 200 km (a 40,000 km plane gave shadow-ray acne stripes)
    e_tot = np.array(sky["dni_rgb"]) * math.sin(math.radians(sky["sun_el"])) + spec_to_rgb(sky["wl"], np.array(sky["e_dif_ground"]))
    out[el < 0] = GROUND_ALBEDO * e_tot / math.pi
    return np.ascontiguousarray(out.astype(np.float32)), wd


# ---- Mitsuba scene -----------------------------------------------------------------------------------


def tabphase_values(n=1 << 18):
    """Mie r_eff 10 um, 550 nm, resampled uniformly in cos(theta) on [-1, 1] (Mitsuba: +1 =
    forward, checked), log-linear in theta between the 0.1 deg samples."""
    # the same table as mie_phase.json["tables"]["r10.0_wl550"] (written by slab_ref.py phase)
    p = np.load(DATA / "refs/clouds/phase/r10.0_wl550.npy")
    th = np.arange(len(p)) * 0.1
    mu = np.linspace(-1, 1, n)
    t = np.degrees(np.arccos(mu))
    return np.exp(np.interp(t, th, np.log(p)))


def scene_dict(mi, sun_el, cam, seed, spp, max_depth=MAX_DEPTH, cloud=True):
    T = mi.ScalarTransform4f
    sky = sky_one(sun_el)
    bmp, _ = env_bitmap(sky)
    d = {
        "type": "scene",
        "integrator": {"type": "volpath", "max_depth": max_depth, "rr_depth": max_depth},  # no roulette: weights stay 1
        "sensor": cam | {
            "sampler": {"type": "independent", "sample_count": spp, "seed": seed},
        },
        "ground": {"type": "rectangle", "to_world": T().scale([200.0, 200.0, 1.0]),
                   "bsdf": {"type": "diffuse", "reflectance": {"type": "rgb", "value": [GROUND_ALBEDO] * 3}}},
        "sun": {"type": "directional", "direction": (-sun_vec(sun_el)).tolist(),
                "irradiance": {"type": "rgb", "value": sky["dni_rgb"]}},
        "sky": {"type": "envmap", "bitmap": mi.Bitmap(bmp), "to_world": T(ENV_TO_WORLD.tolist())},
    }
    if cloud:
        o = np.array(cam["to_world"].matrix)[:3, 3]
        if abs(o[0]) < 4.0 and abs(o[1]) < 4.0 and 2.0 < o[2] < 6.0:
            # camera inside the box: its rays start in the cloud medium (Mitsuba only knows this if
            # the sensor says so; without it the "inside" view saw straight out of the box)
            d["sensor"]["medium"] = {"type": "ref", "id": "cloud_medium"}
        d["cloud"] = {
            "type": "cube", "to_world": T().translate([0, 0, 4.0]).scale([4.0, 4.0, 2.0]),
            "bsdf": {"type": "null"},
            "interior": {"type": "ref", "id": "cloud_medium"},
        }
        d["cloud_medium"] = {
                "type": "heterogeneous",
                "sigma_t": {"type": "gridvolume", "filename": str(VOL), "filter_type": "trilinear",
                            "to_world": T().translate([-4.0, -4.0, 2.0]).scale([8.0, 8.0, 4.0])},
                "scale": 1000.0,  # grid in 1/m, scene in km
                "albedo": {"type": "constvolume", "value": SSA},
                "phase": {"type": "tabphase", "values": ",".join(f"{x:.6e}" for x in tabphase_values())},
                "sample_emitters": True,
        }
    return d


def persp(view):
    import mitsuba as mi

    T = mi.ScalarTransform4f
    v = VIEWS[view]
    return {"type": "perspective", "fov": FOV_Y, "fov_axis": "y", "near_clip": 1e-4, "far_clip": 1e4,
            "to_world": T().look_at(origin=v["origin"], target=v["target"], up=[0, 0, 1]),
            "film": {"type": "hdrfilm", "width": W, "height": H, "rfilter": {"type": "box"}, "pixel_format": "rgb"}}


def ortho_ground():
    import mitsuba as mi

    T = mi.ScalarTransform4f
    # 50 m above the ground looking straight down; sees only the ground inside the 8 x 8 km box
    return {"type": "orthographic", "near_clip": 1e-4, "far_clip": 1.0,
            "to_world": T().look_at(origin=[0, 0, 0.05], target=[0, 0, 0], up=[0, 1, 0]).scale([4.0, 4.0, 1.0]),
            "film": {"type": "hdrfilm", "width": GROUND_RES, "height": GROUND_RES, "rfilter": {"type": "box"}, "pixel_format": "rgb"}}


# Render order in tiers. Tier 1 is the minimal subset clouds-0008 needs and is usable on its own:
# the three views that test what S9's octave model got wrong (thick cloud seen from below, the
# forward-scattering silver lining, the sunlit top) plus ground irradiance at sun 60, two
# independent seed sets each so the noise is measured. Tier 2 adds the other views at the same
# counts; tier 3 continues every job to the clouds-0003 count (2 x 2,048 spp, 2 x 512 for ground).
PRIORITY_VIEWS = ["valley-up", "backlit", "descent-sunbehind"]
TIER_SPP = {1: 256, 2: 256, 3: SPP}
TIER_GROUND_SPP = {1: 128, 2: 128, 3: GROUND_SPP}


# Tier 3 is parked (lead decision 2026-12-11: pod budget goes to integration work); it needs a
# lead go with a pod-hour estimate. STW_MAX_TIER=3 renders it.
MAX_TIER = int(os.environ.get("STW_MAX_TIER", "2"))


def jobs(tier=None):
    tier = MAX_TIER if tier is None else tier
    """Jobs with their pass targets, in render order, up to and including `tier`."""
    out = []
    for t in range(1, tier + 1):
        views = PRIORITY_VIEWS if t == 1 else [v for v in VIEWS if v not in PRIORITY_VIEWS] if t == 2 else list(VIEWS)
        els = [60.0] if t == 1 else [30.0] if t == 2 else GROUND_SUN_EL
        for view in views:
            for st in SETS:
                out.append(dict(name=f"{view}_{st}", sun_el=SUN_EL, cam=("persp", view), spp=TIER_SPP[t], set=st, tier=t))
        for el in els:
            for st in SETS:
                out.append(dict(name=f"ground-irradiance-el{el:02.0f}_{st}", sun_el=el, cam=("ortho", None),
                                spp=TIER_GROUND_SPP[t], set=st, tier=t))
    return out


def gpu_busy(inside_lock):
    """True if an exclusive timing run waits for the GPU lock, or (unless STW_RENDER_SOLO=0)
    anyone else holds it besides us. Lets the reference renders use only an idle GPU."""
    # An exclusive (timing) run waiting for the lock shows as `flock -x 9` (it already holds the
    # gate). Shared users never wait for us, and every gpu-lock call starts short-lived flock
    # processes, so a plain "any flock" test yields after every pass for nothing.
    if subprocess.run(["pgrep", "-fx", "flock -x 9"], capture_output=True).returncode == 0:
        return True
    ino = os.stat("/tmp/stw-gpu.lock").st_ino
    holders = 0
    for line in Path("/proc/locks").read_text().splitlines():
        if f":{ino} " in line and "->" not in line:
            holders += 1
    if os.environ.get("STW_RENDER_SOLO", "1") == "0":
        return False  # rented pod: share the GPU with other shared users, yield only to waiters
    return holders > (1 if inside_lock else 0)


def stage_idle():
    sys.exit(1 if gpu_busy(False) else 0)


def acc_path(name):
    return WORK / "acc" / f"{name}.npz"


def acc_state(name):
    f = acc_path(name)
    if not f.exists():
        return None, 0, 0.0
    z = np.load(f)
    return z["sum"], int(z["passes"]), float(z["seconds"])


def stage_render(budget_s=240.0):
    import mitsuba as mi

    mi.set_variant("cuda_ad_rgb")
    (WORK / "acc").mkdir(parents=True, exist_ok=True)
    t_start = time.time()
    passes = 0
    last_dt = 0.0
    for j in jobs():
        total = j["spp"] // PASS_SPP
        s, done, secs = acc_state(j["name"])
        if done >= total:
            continue
        cam = persp(j["cam"][1]) if j["cam"][0] == "persp" else ortho_ground()
        scene = None
        while done < total:
            # stay inside the lock budget (AGENTS.md: holds of about 5 minutes): start a pass only
            # if it should end in time, judged by the previous pass (scene loads count too)
            if passes and time.time() - t_start + last_dt > budget_s:
                return
            # after the first pass of a hold, yield at once to a waiting timing run; the one pass
            # per hold keeps the renders moving on a busy pod
            if passes and gpu_busy(True):
                print("yield: GPU wanted by another agent", flush=True)
                return
            seed = SETS[j["set"]] + done
            if scene is None:
                scene = mi.load_dict(scene_dict(mi, j["sun_el"], cam, seed, PASS_SPP))
            t0 = time.time()
            img = np.array(mi.render(scene, spp=PASS_SPP, seed=seed), dtype=np.float64)
            dt = time.time() - t0
            last_dt = dt
            passes += 1
            s = img if s is None else s + img
            done += 1
            secs += dt
            tmp = acc_path(j["name"]).with_suffix(".tmp.npz")
            np.savez(tmp, sum=s, passes=done, seconds=secs)
            tmp.rename(acc_path(j["name"]))
            print(f"{j['name']}: pass {done}/{total} {dt:.1f} s", flush=True)


def tier_complete(tier):
    return all(acc_state(j["name"])[1] >= j["spp"] // PASS_SPP for j in jobs(tier))


def stage_done():
    target = {}
    for j in jobs():
        target[j["name"]] = max(target.get(j["name"], 0), j["spp"] // PASS_SPP)
    left = sum(max(0, n - acc_state(k)[1]) for k, n in target.items())
    print(f"{left} passes left; complete tiers: {[t for t in (1, 2, 3) if tier_complete(t)]}")
    sys.exit(0 if left == 0 else 1)


def stage_tier():
    """Print the highest complete tier (0 if none)."""
    print(max([t for t in (1, 2, 3) if tier_complete(t)], default=0))


def stage_depthtest():
    """Energy lost by truncating paths: 16 spp of each view at max depth 1,000 vs MAX_DEPTH."""
    import mitsuba as mi

    mi.set_variant("cuda_ad_rgb")
    f = WORK / "depthtest.json"
    res = json.loads(f.read_text()) if f.exists() else {}
    for view in VIEWS:
        if view in res:
            continue
        r = {}
        for md in (1000, MAX_DEPTH):
            sc = mi.load_dict(scene_dict(mi, SUN_EL, persp(view), 7, 16, max_depth=md))
            t0 = time.time()
            img = np.array(mi.render(sc, spp=16, seed=7))
            r[str(md)] = dict(mean=float(img.mean()), seconds=time.time() - t0)
        r["rel_loss_at_1000"] = 1 - r["1000"]["mean"] / r[str(MAX_DEPTH)]["mean"]
        res[view] = r
        f.write_text(json.dumps(res, indent=1))
        print(view, r, flush=True)


# ---- finish: EXRs, noise, manifest, gallery -----------------------------------------------------------


def lum(img):
    return img @ np.array([0.2126, 0.7152, 0.0722])


def tonemap(img, key):
    x = img / key
    x = x * (1 + x / 16) / (1 + x)  # extended Reinhard, white point 4
    return np.clip(np.where(x <= 0.0031308, 12.92 * x, 1.055 * np.power(np.maximum(x, 1e-12), 1 / 2.4) - 0.055), 0, 1)


TAU_BINS = [0.0, 0.1, 0.3, 1, 3, 10, 30, 100, 300, 1e9]


def stage_finish():
    import flip_evaluator as flip
    import mitsuba as mi
    from PIL import Image

    mi.set_variant("scalar_rgb")  # only writes EXRs; no GPU needed
    exp = json.loads((WORK / "export.json").read_text())
    manifest = dict(task="clouds-0003", generator="layers/clouds/tools/reference/cumulus_ref.py",
                    exporter="layers/clouds/tools/cumulus-export (frozen copy of the S9 CPU density, see s9_density.rs)",
                    mitsuba=mi.__version__, variant="cuda_ad_rgb (renders)", integrator=f"volpath max_depth {MAX_DEPTH}, no Russian roulette",
                    volume=dict(path=str(VOL), sha256=exp["sha256_file"], sha256_quantised_1em4_per_m=exp["sha256_quantised_1em4_per_m"],
                                dims=[320, 320, 160], voxel_m=25.0, box_km=[[-4, 4], [-4, 4], [2, 6]], stats=exp["stats"],
                                seed="0x5339 (S9)", centre="40.668 N, 111.660 W (S9 descent column), ENU frame",
                                taper="smoothstep(0, 400 m, distance to the nearest side wall)"),
                    sun=dict(elevation_deg=SUN_EL, azimuth_deg=SUN_AZ),
                    sun_and_sky_source="libradtran (not Bruneton): uvspec 2.0.6, atmosphere-0002 reference atmosphere, Kurucz solar, "
                                       "DISORT 16 streams pseudo-spherical; sun = direct normal irradiance at 4 km, sky = radiance dome "
                                       "at the ground, envmap lower hemisphere = clear-sky ground radiance 0.3 (E_dir + E_dif) / pi",
                    ground="Lambertian albedo 0.3, 400 x 400 km plane",
                    medium=f"heterogeneous, albedo {SSA}, tabphase from Mie r_eff 10 um at 550 nm (bench/refs/public/clouds/mie_phase.json)",
                    depth_test=json.loads((WORK / "depthtest.json").read_text()) if (WORK / "depthtest.json").exists() else None, units="linear Rec.709 RGB radiance, Y-normalised W m^-2 sr^-1 (x683 = cd/m^2)",
                    complete_tier=max([t for t in (1, 2, 3) if tier_complete(t)], default=0),
                    views={}, ground_irradiance={})
    (OUT / "exr").mkdir(parents=True, exist_ok=True)
    tiles = []
    lumtau = ["view,tau_lo,tau_hi,pixels,Y_mean,Y_p10,Y_p50,Y_p90"]
    for view in list(VIEWS) + [f"ground-irradiance-el{el:02.0f}" for el in GROUND_SUN_EL]:
        imgs, secs, spp_sets = [], 0.0, []
        for s in SETS:
            sm, n, sc = acc_state(f"{view}_{s}")
            if n == 0:
                break
            imgs.append((sm / n).astype(np.float32))
            secs += sc
            spp_sets.append(n * PASS_SPP)
        if len(imgs) < len(SETS):
            continue  # not rendered yet (tiers)
        ref = 0.5 * (imgs[0] + imgs[1])
        files = {}
        for nm, im in (("a", imgs[0]), ("b", imgs[1]), ("mean", ref)):
            p = OUT / "exr" / f"{view}_{nm}.exr"
            mi.Bitmap(im).write(str(p))
            files[nm] = dict(file=str(p.relative_to(OUT)), sha256=hashlib.sha256(p.read_bytes()).hexdigest())
        if view.startswith("ground"):
            el = float(view[-2:])
            E = lum(ref) * math.pi / GROUND_ALBEDO  # Lambertian: L = albedo E / pi
            Ea, Eb = lum(imgs[0]) * math.pi / GROUND_ALBEDO, lum(imgs[1]) * math.pi / GROUND_ALBEDO
            sky = sky_one(el)
            clear = float(lum(np.array(sky["dni_rgb"])) * math.sin(math.radians(el)) + lum(spec_to_rgb(sky["wl"], np.array(sky["e_dif_ground"]))))
            manifest["ground_irradiance"][view] = dict(
                files=files, sun_elevation_deg=el, spp_per_set=spp_sets, render_seconds=round(secs, 1),
                note="E = pi L / 0.3 from an orthographic camera 50 m above the ground; Y channel in W m^-2 (Y-normalised)",
                mean_E=float(E.mean()), clear_sky_E_libradtran_no_cloud=clear,
                noise_rel_rms_per_pixel_one_set=float(np.sqrt(np.mean((Ea - Eb) ** 2) / 2) / E.mean()),
                noise_rel_mean_between_sets=float(abs(Ea.mean() - Eb.mean()) / E.mean()))
            tiles.append((view, tonemap(ref, np.percentile(lum(ref), 99) / 2)))
            continue
        _, fa, _ = flip.evaluate(imgs[0], imgs[1], "HDR", applyMagma=False)
        key = float(np.percentile(lum(ref), 99.5)) / 3
        la, lb = tonemap(imgs[0], key), tonemap(imgs[1], key)
        _, fl, _ = flip.evaluate(la, lb, "LDR", applyMagma=False)
        # cloud pixels: line-of-sight optical depth > 0.1 (stage masks)
        mask = np.load(WORK / f"tau_{view}.npy") > 0.1
        rel = (lum(imgs[0]) - lum(imgs[1]))[mask] / np.maximum(lum(ref)[mask], 1e-9)
        manifest["views"][view] = dict(
            files=files, camera=VIEWS[view], fov_y_deg=FOV_Y, resolution=[W, H], spp_per_set=spp_sets, render_seconds=round(secs, 1),
            noise=dict(flip_hdr_a_vs_b=float(fa), flip_ldr_a_vs_b=float(fl), ldr_tonemap_key=key,
                       lum_rel_rmse_cloud_px_a_vs_b=float(np.sqrt(np.mean(rel**2))), cloud_px_fraction=float(mask.mean()),
                       cloud_px_definition="line-of-sight optical depth > 0.1",
                       note="a vs b compares the two independent renders (spp_per_set each; FLIP and RMSE of a vs b); the published mean "
                            "has about half the rms noise of a vs b"),
            mean_luminance=float(lum(ref).mean()))
        tiles.append((view, tonemap(ref, key)))
        tau = np.load(WORK / f"tau_{view}.npy")
        pt = OUT / "exr" / f"{view}_tau.exr"
        mi.Bitmap(tau.astype(np.float32)).write(str(pt))
        manifest["views"][view]["files"]["line_of_sight_tau"] = dict(file=str(pt.relative_to(OUT)), sha256=hashlib.sha256(pt.read_bytes()).hexdigest())
        Y = lum(ref)
        for lo, hi in zip(TAU_BINS[:-1], TAU_BINS[1:]):
            sel = (tau >= lo) & (tau < hi)
            if sel.sum() >= 20:
                v = Y[sel]
                lumtau.append(f"{view},{lo:g},{hi:g},{int(sel.sum())},{v.mean():.5g},{np.percentile(v, 10):.5g},"
                              f"{np.percentile(v, 50):.5g},{np.percentile(v, 90):.5g}")
        print(view, manifest["views"][view]["noise"], flush=True)
    (PUB / "cumulus_box_manifest.json").write_text(json.dumps(manifest, indent=1))
    (PUB / "cumulus_box_lum_vs_tau.csv").write_text("\n".join(lumtau) + "\n")
    # gallery: contact sheet (views at 480 x 270, ground maps at 270 x 270)
    GALLERY.mkdir(parents=True, exist_ok=True)
    sheet = Image.new("RGB", (480 * 4, 270 * 2), (0, 0, 0))
    for k, (nm, t) in enumerate(tiles):
        im = Image.fromarray((t * 255).astype(np.uint8))
        im = im.resize((270, 270) if nm.startswith("ground") else (480, 270), Image.LANCZOS)
        sheet.paste(im, ((k % 4) * 480, (k // 4) * 270))
    sheet.save(GALLERY / "310-cloudref-mitsuba-views.jpg", quality=88)
    for nm, t in tiles:
        if nm in ("backlit", "valley-up"):
            Image.fromarray((t * 255).astype(np.uint8)).save(GALLERY / f"310-cloudref-mitsuba-{nm}.jpg", quality=90)
    print("manifest and gallery written")


def _march_kernel():
    import numba

    @numba.njit(parallel=True, cache=True)
    def march(o, d, vol, step):
        """Optical depth along each ray through the box [-4, 4] x [-4, 4] x [2, 6] km (nearest voxel)."""
        n = o.shape[0]
        tau = np.zeros(n)
        lo = np.array([-4.0, -4.0, 2.0])
        hi = np.array([4.0, 4.0, 6.0])
        for i in numba.prange(n):
            t0, t1 = 0.0, 1e9
            for a in range(3):
                if abs(d[i, a]) < 1e-12:
                    if o[i, a] < lo[a] or o[i, a] > hi[a]:
                        t0, t1 = 1.0, 0.0
                    continue
                ta = (lo[a] - o[i, a]) / d[i, a]
                tb = (hi[a] - o[i, a]) / d[i, a]
                t0 = max(t0, min(ta, tb))
                t1 = min(t1, max(ta, tb))
            t = t0 + 0.5 * step
            acc = 0.0
            while t < t1:
                x = o[i, 0] + t * d[i, 0]
                y = o[i, 1] + t * d[i, 1]
                z = o[i, 2] + t * d[i, 2]
                ix = min(max(int((x + 4.0) / 0.025), 0), 319)
                iy = min(max(int((y + 4.0) / 0.025), 0), 319)
                iz = min(max(int((z - 2.0) / 0.025), 0), 159)
                acc += vol[iz, iy, ix] * step * 1000.0  # sigma in 1/m, step in km
                t += step
            tau[i] = acc
        return tau

    return march


def stage_masks():
    """Line-of-sight cloud optical depth per pixel, from Mitsuba's own camera rays (so pixel
    orientation matches the renders) marched through the exported volume on the CPU.
    'Cloud pixel' = tau > 0.1 (transmittance < 0.905), used for the luminance RMSE."""
    os.environ.setdefault("DRJIT_LIBLLVM_PATH", "/usr/lib/x86_64-linux-gnu/libLLVM-20.so")  # system LLVM 14 is too old
    import mitsuba as mi

    mi.set_variant("llvm_ad_rgb")

    raw = VOL.read_bytes()
    vol = np.frombuffer(raw[48:], "<f4").reshape(160, 320, 320).astype(np.float64)
    march = _march_kernel()
    for view in VIEWS:
        f = WORK / f"tau_{view}.npy"
        if f.exists():
            continue
        sensor = mi.load_dict(persp(view))
        yy, xx = np.meshgrid((np.arange(H) + 0.5) / H, (np.arange(W) + 0.5) / W, indexing="ij")
        pos = mi.Point2f(xx.ravel().astype(np.float32), yy.ravel().astype(np.float32))
        ray, _ = sensor.sample_ray(0.0, 0.0, pos, mi.Point2f(0.5, 0.5))
        o = np.stack([np.array(ray.o.x), np.array(ray.o.y), np.array(ray.o.z)], -1).astype(np.float64)
        d = np.stack([np.array(ray.d.x), np.array(ray.d.y), np.array(ray.d.z)], -1).astype(np.float64)
        tau = march(o, d, vol, 0.0125).reshape(H, W)
        np.save(f, tau)
        print(view, "cloud pixel fraction (tau > 0.1):", round(float((tau > 0.1).mean()), 4), flush=True)


STAGES = {"idle": stage_idle, "tier": stage_tier, "masks": stage_masks, "export": stage_export, "sky": stage_sky, "depthtest": stage_depthtest, "finish": stage_finish, "done": stage_done}

if __name__ == "__main__":
    which = sys.argv[1]
    if which == "render":
        stage_render(float(sys.argv[2]) if len(sys.argv) > 2 else 240.0)
    else:
        STAGES[which]()
