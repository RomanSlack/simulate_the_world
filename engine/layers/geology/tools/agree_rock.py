#!/usr/bin/env python3
"""Do the forms of a rock face agree? (AGENTS.md rule 4; table in docs/research/agree-rock-2026-12-25.md)

Runs rockface.slang itself on the CPU (slangc to C++, no twin to keep in step). For each rock type,
face, sun and distance it compares what the shader draws at that footprint with the mean of its own
near form (1 cm a pixel) over the same footprints: reflectance, sun share, light after the normals,
and the spread between pixels. Near is the truth.

Usage: agree_rock.py [--quick] [--check] [--shaders DIR]   DIR holds another rockface.slang to test
--check runs quartzite only and exits 1 when light steps by more than 5 % (9 % lit from behind) or a colour ratio by 3 %.
It also fails when a face turned away from the sun is over 8 % off the plain face, or a sun share is above 1.05.
Needs slangc ($SLANGC or $STW_DATA/tools/slang) and g++."""
import argparse, ctypes as C, json, multiprocessing as mp, os, subprocess, sys, tempfile
from pathlib import Path
import numpy as np

L = Path(__file__).resolve().parents[2]
SLANGC = os.environ.get("SLANGC", os.environ.get("STW_DATA", "/data/stw") + "/tools/slang/2026.23.1/bin/slangc")
PIX = 2.5e-4  # rad a pixel, near vv009's 1/3361 and the owner view
LITH = {2: "quartzite", 3: "carbonate", 4: "shale", 5: "granite"}
FACES = {"slab": (52.7, 340.1), "cliff": (65.0, 270.0), "slope": (38.0, 200.0)}  # dip, facing (deg)
BED = (52.7, 340.1)
NEAR = 0.01

KERNEL = """#include "procgen.slang"
[[vk::binding(0, 0)]] StructuredBuffer<float4> pts; // 5 per item
[[vk::binding(1, 0)]] RWStructuredBuffer<float4> res; // 2 per item
OctaveSeed3 qz_seed(uint slot) { OctaveSeed3 o; o.s = uint3(slot * 7919u + 13u); o.off = uint3(slot * 104729u); return o; }
#include "quartzite.slang"
#include "rockface.slang"
[shader("compute")] [numthreads(1, 1, 1)]
void face_main(uint3 id : SV_DispatchThreadID)
{
    float4 a = pts[5u * id.x], b = pts[5u * id.x + 1u], s = pts[5u * id.x + 2u], n = pts[5u * id.x + 3u], w = pts[5u * id.x + 4u];
    // a: point (m), evaluated footprint. b: eye direction, lithology. s: sun, sun weight.
    // n: face normal, sky weight. w: bed normal, distance.
    QzIn i = (QzIn)0;
    float3 u = a.xyz * 256.0;
    i.q.p = int3(floor(u));
    i.q.sub = u - floor(u);
    i.fp = a.w;
    i.p = -w.w * b.xyz;
    i.n_geo = n.xyz;
    i.up = float3(0.0, 0.0, 1.0);
    i.sun = s.xyz;
    float3 strike = normalize(cross(i.up, w.xyz));
    float3x3 N = float3x3(strike, cross(w.xyz, strike), w.xyz);
    LatticePoint3 q;
    float3 v = mul(N, a.xyz) * 256.0;
    q.p = int3(floor(v));
    q.sub = v - floor(v);
    RfOut r = rock_face(i, q, N, uint(b.w) & 15u, false, 0.0);
    // the resolve's rock light over terrain's (app.slang f_rock), flat sky
    float num = s.w * max(dot(r.n, s.xyz), 0.0) * r.sun + n.w * (0.6 + 0.4 * r.n.z);
    float den = s.w * max(dot(n.xyz, s.xyz), 0.0) + n.w * (0.6 + 0.4 * n.z);
    res[2u * id.x] = float4(clamp(r.refl, 0.05, 4.0), r.sun);
    if (b.w >= 16.0) // --normals: the drawn normal itself
        res[2u * id.x + 1u] = float4(r.n, 0.0);
    else
        res[2u * id.x + 1u] = float4(num / den, max(dot(r.n, s.xyz), 0.0), dot(r.n, n.xyz), 0.0);
}"""
LIB = None


def build(shaders):
    global LIB
    t = tempfile.mkdtemp(prefix="agree_rock_")
    Path(t, "k.slang").write_text(KERNEL)
    inc = [x for d in (Path(shaders), L / "geology/shaders", L / "materials/shaders/include", L / "procgen-core/shaders") for x in ("-I", str(d))]
    subprocess.run([SLANGC, "k.slang", "-target", "cpp", "-entry", "face_main", "-stage", "compute", "-matrix-layout-column-major", *inc, "-o", "k.cpp"], cwd=t, check=True, stderr=subprocess.DEVNULL)
    subprocess.run(["g++", "-O2", "-std=c++17", "-w", "-shared", "-fPIC", "-I", str(Path(SLANGC).parents[1] / "include"), "k.cpp", "-o", "k.so"], cwd=t, check=True)
    LIB = C.CDLL(t + "/k.so")


def run(p):
    n = len(p)
    p = np.ascontiguousarray(p, np.float32)
    r = np.zeros((n, 2, 4), np.float32)
    g = (C.c_void_p * 4)(p.ctypes.data, 5 * n, r.ctypes.data, 2 * n)
    LIB.face_main((C.c_uint32 * 6)(0, 0, 0, n, 1, 1), None, g)
    return r


def direction(el, az):
    e, a = np.radians(el), np.radians(az)
    return np.array([np.cos(e) * np.sin(a), np.cos(e) * np.cos(a), np.sin(e)])


# sun normal and sky irradiance (relative, clear sky) by sun height
LIGHT = {20: (620.0, 60.0), 45: (850.0, 85.0), 65: (920.0, 100.0)}


def case(job):
    lith, face, el, side, dist, pixels, sub = job
    rng = np.random.default_rng([lith, el, int(dist), len(face)])
    dip, az = FACES[face]
    n = direction(90.0 - dip, az)
    along = np.cross([0.0, 0.0, 1.0], n)
    along /= np.linalg.norm(along)
    down = np.cross(n, along)
    eye = direction(5.0, az + 20.0)
    sun = direction(el, az + (30.0 if side == "front" else 150.0))
    e_sun, e_sky = LIGHT[el]
    bed = direction(90.0 - BED[0], BED[1])
    fp = max(dist * PIX / max(abs(eye @ n), 0.25), 0.0008)
    c = rng.uniform(-1500, 1500, (pixels, 2))

    def draw(xy, f):
        m = len(xy)
        p = np.zeros((m, 5, 4))
        p[:, 0, :3] = xy[:, :1] * along + xy[:, 1:] * down
        p[:, 0, 3] = f
        p[:, 1] = [*eye, lith]
        p[:, 2] = [*sun, e_sun]
        p[:, 3] = [*n, e_sky]
        p[:, 4] = [*bed, dist]
        return run(p)

    far = draw(c, fp)
    near = np.zeros_like(far)
    if fp > NEAR:
        half = np.zeros((2, pixels))
        lum = np.array([0.2126, 0.7152, 0.0722])
        for h in range(2):
            o = rng.uniform(-0.5, 0.5, (pixels, sub, 2)) * fp
            s = draw((c[:, None] + o).reshape(-1, 2), NEAR).reshape(pixels, sub, 2, 4).astype(float)
            s[:, :, 1, 3] = (s[:, :, 0, :3] @ lum) * s[:, :, 1, 0]  # lit luminance
            m = s.mean(1)
            near += m / 2
            half[h] = m[:, 1, 3]
        spread = np.sqrt(max(np.cov(half)[0, 1], 0.0)) / half.mean()  # free of sampling noise
    else:
        near, spread = far, None
    lum = np.array([0.2126, 0.7152, 0.0722])
    lit = (far[:, 0, :3] @ lum) * far[:, 1, 0]
    fl = lit.mean()
    if spread is None:
        nl, spread = fl, lit.std() / fl
    else:
        nl = near[:, 1, 3].mean()
    out = dict(lith=LITH[lith], face=face, el=el, side=side, dist=dist, fp=round(float(fp), 4),
               far_rgb=far[:, 0, :3].mean(0).tolist(), near_rgb=near[:, 0, :3].mean(0).tolist(),
               far_sun=float(far[:, 0, 3].mean()), near_sun=float(near[:, 0, 3].mean()),
               far_turn=float(far[:, 1, 1].mean() / max(sun @ n, 1e-3)), near_turn=float(near[:, 1, 1].mean() / max(sun @ n, 1e-3)),
               far_bend=float(far[:, 1, 2].mean()), near_bend=float(near[:, 1, 2].mean()),
               far_lit=float(fl), near_lit=float(nl), far_spread=float(lit.std() / fl), near_spread=float(spread),
               far_dark=float((lit < 0.5 * np.median(lit)).mean()),
               away=float(far[:, 1, 0].mean()) if sun @ n < -0.35 else None, peak=float(far[:, 0, 3].max()))
    return out




def normals():
    """Mean drawn normal over random points of a face, by footprint: along the dip line, across it, and off the face."""
    rng = np.random.default_rng(5)
    for lith in (2, 5):
        for face, (dip, az) in FACES.items():
            n = direction(90.0 - dip, az)
            along = np.cross([0.0, 0.0, 1.0], n)
            along /= np.linalg.norm(along)
            down = np.cross(n, along)
            for fp in (0.01, 0.03, 0.1, 0.3, 1.0, 3.0, 10.0, 40.0):
                xy = rng.uniform(-3000, 3000, (60000, 2))
                p = np.zeros((len(xy), 5, 4))
                p[:, 0, :3] = xy[:, :1] * along + xy[:, 1:] * down
                p[:, 0, 3] = fp
                p[:, 1] = [*direction(5.0, az + 20.0), lith + 16]
                p[:, 2] = [*direction(45, az + 30.0), 850.0]
                p[:, 3] = [*n, 85.0]
                p[:, 4] = [*direction(90.0 - BED[0], BED[1]), fp / PIX]
                m = run(p)[:, 1, :3].mean(0)
                print(f"{LITH[lith]:9} {face:5} fp {fp:5.2f}  along {m @ along:+.3f}  down {m @ down:+.3f}  off the face {m @ n:.3f}")
def main():
    a = argparse.ArgumentParser()
    a.add_argument("--quick", action="store_true")
    a.add_argument("--check", action="store_true")
    a.add_argument("--shaders", default=str(L / "geology/shaders"))
    a.add_argument("--json")
    a.add_argument("--normals", action="store_true")
    a = a.parse_args()
    assert Path(a.shaders, "rockface.slang").is_file(), f"no rockface.slang in {a.shaders}"
    build(Path(a.shaders).resolve())
    if a.normals:
        return normals()
    px, sub = (600, 60) if a.quick else (3000, 200)
    dists = (5, 60, 300, 1000, 3000, 17000) if not a.quick else (5, 300, 3000, 17000)
    jobs = [(l, f, el, sd, float(d), px, sub) for l in LITH for f in FACES for el in LIGHT for sd in ("front", "back") for d in dists
            if (l == 2 or f == "slab" and not a.check) and (sd == "front" or el != 45)]
    with mp.get_context("fork").Pool(int(os.environ.get("JOBS", "8"))) as pool:
        rows = pool.map(case, jobs, chunksize=1)
    bad = 0
    print("rock      face  sun      dist  footprint | reflectance r g b: drawn, near mean | sun share | turn n.s | light drawn / near | spread drawn, near | dark share, highest sun share, light of a shaded face over the plain one")
    for r in rows:
        k = r["far_lit"] / r["near_lit"]
        f, m = np.array(r["far_rgb"]), np.array(r["near_rgb"])
        tint = max(abs(f[0] / f[1] / (m[0] / m[1]) - 1), abs(f[2] / f[1] / (m[2] / m[1]) - 1))
        fail = abs(k - 1) > (0.09 if a.check and r["side"] == "back" else 0.05) or tint > 0.03
        fail = fail or r["peak"] > 1.05 or (r["away"] is not None and abs(r["away"] - 1) > 0.08)  # shaded face against the plain one: relief alone gives 0.96 to 1.07, the fault of 5e9d695f 1.13 to 1.19
        bad += fail
        print(f"{r['lith']:9} {r['face']:5} {r['el']} {r['side']:5} {r['dist']:6.0f} {r['fp']:7.3f} | {f[0]:.3f} {f[1]:.3f} {f[2]:.3f}, {m[0]:.3f} {m[1]:.3f} {m[2]:.3f} | "
              f"{r['far_sun']:.3f} {r['near_sun']:.3f} | {r['far_turn']:.3f} {r['near_turn']:.3f} | {k:.3f} | {r['far_spread']:.3f} {r['near_spread']:.3f} | {r['far_dark']:.3f} {r['peak']:.2f} {'' if r['away'] is None else format(r['away'], '.3f')} {'STEP' if fail else ''}")
    if a.json:
        Path(a.json).write_text(json.dumps(rows))
    print(f"{bad} of {len(rows)} rows step")
    sys.exit(1 if a.check and bad else 0)


if __name__ == "__main__":
    main()
