#!/usr/bin/env python3
"""Rock at every distance: cover, colour and light where one form hands over to the next (rule 4).

Runs rock.slang, rockface.slang and rock_unmix.slang themselves on the CPU (slangc to C++).
  light   what a rock face drawn at one distance sends back over what the flat plane under it would,
          by the sun's angle to the face, down to a grazing sun; and the contrast, the pattern and
          the dark share of a view averaged down against the view drawn from further away
  cover   rock_main over the real field and the 1.2 m lidar normals of the Olympus box, the same
          ground points at every footprint: rock share, and the resolve's mean albedo (rock_unmix,
          plus one line of app.slang ported below) by slope

Usage (on a pod): rock_handover.py light|cover [--quick] [--means] [--check] [--shaders DIR]   DIR: another geology/shaders
Needs numpy, slangc ($SLANGC or $STW_DATA/tools/slang) and g++."""
import argparse, ctypes as C, json, multiprocessing as mp, os, struct, subprocess, tempfile
from pathlib import Path
import numpy as np

L = Path(__file__).resolve().parents[2]
STW = Path(os.environ.get("STW_DATA", "/data/stw"))
SLANGC = os.environ.get("SLANGC", str(STW / "tools/slang/2026.23.1/bin/slangc"))
LUM = np.array([0.2126, 0.7152, 0.0722])

KERNEL = """#include "rock.slang"
#include "rock_unmix.slang"
[[vk::binding(40, 0)]] StructuredBuffer<float4> tin;    // four per item
[[vk::binding(41, 0)]] RWStructuredBuffer<float4> tout; // two per item
[[vk::binding(42, 0)]] StructuredBuffer<float4> ends_in;
// a: point (m), footprint. b: eye, lithology. c: sun. d: face normal.
[shader("compute")] [numthreads(1, 1, 1)]
void face_main(uint3 id : SV_DispatchThreadID)
{
    float4 a = tin[4u * id.x], b = tin[4u * id.x + 1u], c = tin[4u * id.x + 2u], d = tin[4u * id.x + 3u];
    QzIn i = (QzIn)0;
    i.q.p = int3(floor(a.xyz * 256.0));
    i.q.sub = frac(a.xyz * 256.0);
    i.fp = a.w;
    i.p = -1000.0 * b.xyz;
    i.n_geo = d.xyz;
    i.up = F.up0.xyz;
    i.sun = c.xyz;
    float3x3 N = block_frame();
    LatticePoint3 q;
    float3 v = mul(N, a.xyz) * 256.0;
    q.p = int3(floor(v));
    q.sub = frac(v);
    RfOut r = rock_face(i, q, N, uint(b.w), false, 0.0 MORE);
    tout[2u * id.x] = float4(clamp(r.refl, 0.05, 4.0), r.sun);
    tout[2u * id.x + 1u] = float4(r.n, 0.0);
}
// a: geology.rock texel. b: terrain's albedo.
[shader("compute")] [numthreads(1, 1, 1)]
void unmix_main(uint3 id : SV_DispatchThreadID)
{
    float4 ends[9];
    for (uint k = 0u; k < 9u; ++k) ends[k] = ends_in[k];
    float4 rk = tin[4u * id.x];
    RockMix m = rock_unmix(rk, tin[4u * id.x + 1u].xyz, ends);
    // app.slang, after rock_unmix: the ground between the rocks is duff and dry grass
    float3 rho = tin[4u * id.x + 1u].xyz;
    float3 rest = m.valid ? lerp(m.stand_on_rock ? rho : m.a_rest, float3(.150, .124, .076), smoothstep(.12, .6, rk.y)) : rho;
    tout[2u * id.x] = float4(m.e * m.a_rock + (1.0 - m.e) * rest, m.e);
    tout[2u * id.x + 1u] = float4(m.a_rock, m.stand_on_rock ? 1.0 : 0.0);
}
"""

MAIN = r"""
#include "k.cpp"
#include <cstring>
#include <cstdlib>
struct Tex : IRWTexture
{
    float* d; uint32_t w, h, n;
    Tex(float* d, uint32_t w, uint32_t h, uint32_t n) : d(d), w(w), h(h), n(n) {}
    TextureDimensions GetDimensions(int) override { TextureDimensions t; t.reset(); t.width = w; t.height = h; return t; }
    void* refAt(const uint32_t* p) override { if (p[0] >= w || p[1] >= h) abort(); return d + (size_t(p[1]) * w + p[0]) * n; }
    void Load(const int32_t* p, void* o, size_t s) override { memcpy(o, refAt((const uint32_t*)p), s); }
    void Sample(SamplerState, const float*, void*, size_t) override { abort(); }
    void SampleLevel(SamplerState, const float*, float, void*, size_t) override { abort(); }
};
struct Buf { void* p; uint64_t n; };
template<class B> void bind(B& b, Buf v) { b.data = (decltype(b.data))v.p; b.count = v.n / sizeof(*b.data); }
extern "C" void run(int what, uint32_t items, uint32_t w, uint32_t h, void* frame, Buf* b, float* depth, float* normal, float* rock, float* out)
{
    GlobalParams_0 g = {};
    g.F_0 = (decltype(g.F_0))frame;
    bind(g.rock_tables_0, b[0]); bind(g.rock_slots_0, b[1]); bind(g.rock_cells_0, b[2]); bind(g.rock_mask_base_0, b[3]);
    bind(g.rock_masks_0, b[4]); bind(g.rock_cover_base_0, b[5]); bind(g.rock_cover_0, b[6]); bind(g.qz_seeds_0, b[7]);
    bind(g.tin_0, b[8]); bind(g.ends_in_0, b[9]);
    g.tout_0.data = (decltype(g.tout_0.data))out; g.tout_0.count = items * 2;
    Tex td(depth, w, h, 1), tn(normal, w, h, 4), tr(rock, w, h, 4);
    g.vis_depth_0.texture = &td; g.terrain_normal_0.texture = &tn; g.surface_ldr_0.texture = &tn;
    g.out_rock_0.texture = &tr;
    ComputeVaryingInput v = {};
    v.endGroupID = uint3(items, 1, 1);
    if (what == 0) face_main(&v, nullptr, &g);
    if (what == 1) unmix_main(&v, nullptr, &g);
    v.endGroupID = uint3((w + 7) / 8, (h + 7) / 8, 1);
    if (what == 2) rock_main(&v, nullptr, &g);
}
"""
LIB = None


def build(shaders):
    global LIB
    t = tempfile.mkdtemp(prefix="rock_handover_")
    # lanes add arguments to rock_face: a call with zeros for them
    at = next(d for d in (Path(shaders), L / "geology/shaders") if (d / "rockface.slang").exists())
    sig = (at / "rockface.slang").read_text().split("RfOut rock_face(")[1].split(")")[0]
    Path(t, "k.slang").write_text(KERNEL.replace(" MORE", ", 0.0" * (sig.count(",") - 5)))
    Path(t, "main.cpp").write_text(MAIN)
    inc = [x for d in (Path(shaders), L / "geology/shaders", L / "materials/shaders/include", L / "procgen-core/shaders") for x in ("-I", str(d))]
    subprocess.run([SLANGC, "k.slang", "-target", "cpp", "-entry", "face_main", "-entry", "unmix_main", "-entry", "rock_main", "-stage", "compute",
                    "-matrix-layout-column-major", *inc, "-o", "k.cpp"], cwd=t, check=True, stderr=subprocess.DEVNULL)
    subprocess.run(["g++", "-O2", "-std=c++17", "-w", "-ffp-contract=off", "-shared", "-fPIC", "main.cpp", "-o", "k.so"], cwd=t, check=True)
    LIB = C.CDLL(t + "/k.so")


class Buf(C.Structure):
    _fields_ = [("p", C.c_void_p), ("n", C.c_uint64)]


SEEDS = np.array([[k * 7919 + 13] * 3 + [0] if s == 0 else [k * 104729] * 3 + [0] for k in range(20) for s in (0, 1)], np.uint32)


def call(what, items, frame, tin=None, field=None, ends=None, size=(1, 1), depth=None, normal=None):
    none = np.zeros(4, np.uint32)
    bufs = list(field or [none] * 7) + [SEEDS, none if tin is None else tin, none if ends is None else ends]
    b = (Buf * 10)(*[Buf(x.ctypes.data, x.nbytes) for x in bufs])
    w, h = size
    out, rock = np.zeros((max(items, 1), 2, 4), np.float32), np.zeros((h, w, 4), np.float32)
    depth = np.ones((h, w), np.float32) if depth is None else depth
    normal = np.ones((h, w, 4), np.float32) if normal is None else normal
    fp = lambda a: a.ctypes.data_as(C.POINTER(C.c_float))
    LIB.run(what, items, w, h, C.c_void_p(frame.ctypes.data), b, fp(depth), fp(normal), fp(rock), fp(out))
    return rock if what == 2 else out


FRAME = np.dtype([("inv", "<f4", (4, 4)), ("cam", "<f4", 4), ("dims", "<u4", 4), ("key", "<u4", 4), ("frac", "<f4", 4), ("ji", "<f4", 4), ("jj", "<f4", 4),
                  ("q", "<i4", 4), ("sub", "<f4", 4), ("bed", "<f4", 4), ("ja", "<f4", 4), ("jb", "<f4", 4), ("up0", "<f4", 4), ("rel", "<f4", 4), ("aq", "<i4", 4),
                  ("mat", "<u4", 4), ("sun", "<f4", 4), ("sunw", "<f4", 4), ("skyw", "<f4", 4), ("cj", "<i4", 4), ("cjsub", "<f4", 4)])


# ---------------------------------------------------------------- light
def direction(el, az):
    e, a = np.radians(el), np.radians(az)
    return np.array([np.cos(e) * np.sin(a), np.cos(e) * np.cos(a), np.sin(e)])


FACES = {"slab": (52.7, 340.1), "cliff": (65.0, 270.0), "slope": (38.0, 200.0)}  # dip, facing
# sky irradiance over the sun's (normal to the beam), clear sky; an estimate
SKY = {5: 0.12, 10: 0.11, 20: 0.10, 35: 0.10, 50: 0.10, 65: 0.11}
PIX = 2.5e-4


def boxed(a, k):
    s = a.shape[0] // k
    return a.reshape(s, k, s, k, *a.shape[2:]).mean((1, 3))


def light_case(job):
    face, lith, el, off, patches, px, points = job
    dip, az = FACES[face]
    n = direction(90 - dip, az)
    sun = direction(el, az + off)
    up = np.array([0, 0, 1.0])
    along = np.cross(up, n); along /= np.linalg.norm(along)
    down = np.cross(n, along)
    f = np.zeros(1, FRAME)
    f["up0"][0, :3], f["bed"][0, :3] = up, direction(90 - 52.7, 340.1)
    rng = np.random.default_rng([lith, el, off, len(face)])
    spots = rng.uniform(-1500, 1500, (points, 2)) @ np.stack([along, down])
    centre = rng.uniform(-1500, 1500, (patches, 2))
    sky = SKY[el]
    plane = max(sun @ n, 0) + sky * (0.6 + 0.4 * n[2])
    eye = (n + 0.35 * along) / np.linalg.norm(n + 0.35 * along)

    def look(p, fp):
        t = np.zeros((len(p), 4, 4), np.float32)
        t[:, 0, :3], t[:, 0, 3], t[:, 1], t[:, 2, :3], t[:, 3, :3] = p, fp, [*eye, lith], sun, n
        r = call(0, len(p), f, tin=t).astype(float)
        nn, share = r[:, 1, :3], r[:, 0, 3]
        ns = np.maximum(nn @ sun, 0)
        return r[:, 0, :3] @ LUM, share, nn, ns, ns * share + sky * (0.6 + 0.4 * nn[:, 2])

    rows, images = [], {}
    for fp in (0.00125, 0.005, 0.02, 0.08, 0.32, 1.28, 5.12, 20.48):
        lit = []
        for c in centre:
            # the same ground for a view and the one 4 times further away
            g = (np.arange(px) - px / 2 + 0.5) * fp
            x, y = np.meshgrid(c[0] + g, c[1] + g)
            pos = x[..., None] * along + y[..., None] * down
            refl, share, nn, ns, e = look(pos.reshape(-1, 3), fp)
            lit.append((refl * e / plane).reshape(px, px))
        refl, share, nn, ns, e = look(spots, fp)
        acc = [v.mean() for v in (refl, share, ns, ns * share, e, refl * e)]
        rows.append([fp, acc[0], acc[1], acc[2] / max(sun @ n, 1e-3), acc[3] / max(sun @ n, 1e-3), acc[4] / plane, acc[5] / plane])
        images[fp] = np.array(lit)
    if not patches:
        return dict(lith=lith, beta=float(np.degrees(np.arcsin(sun @ n))), rows=rows)
    # hand-over: the view averaged by 4 against the middle quarter of the view from 4 times further away
    hand, fps = [], list(images)
    for a, b in zip(fps, fps[1:]):
        x = np.array([boxed(i, 4) for i in images[a]])
        q = px // 4
        s = (px - q) // 2
        y = images[b][:, s:s + q, s:s + q]
        dark = lambda v: float((v < 0.5 * np.median(images[b])).mean())
        corr = np.corrcoef(x.ravel(), y.ravel())[0, 1]
        hand.append([a, b, x.mean(), y.mean(), x.std() / x.mean(), y.std() / y.mean(), corr, dark(x), dark(y)])
    # contrast of one view boxed to 1 .. 64 pixels
    scale = {fp: [float(np.array([boxed(i, k) for i in images[fp]]).std() / images[fp].mean()) for k in (1, 2, 4, 8, 16, 32, 64)] for fp in fps}
    return dict(face=face, lith=lith, el=el, off=off, beta=float(np.degrees(np.arcsin(sun @ n))), rows=rows, hand=hand, scale=scale)


def light(a):
    bad = []
    offs = (0, 60, 90, 120, 180)
    jobs = [(f, l, el, o, 0 if a.means else 6, 64, 6000 if a.quick else 20000) for f in FACES for l in ((2,) if a.quick else (2, 5)) for el in SKY for o in offs
            if (l == 2 or f == "slab")]
    with mp.get_context("fork").Pool(a.jobs) as pool:
        res = pool.map(light_case, jobs, chunksize=1)
    if a.json:
        Path(a.json).write_text(json.dumps(res))
    bins = [(-90, -20), (-20, 0), (0, 8), (8, 16), (16, 30), (30, 50), (50, 91)]
    fps = [r[0] for r in res[0]["rows"]]
    names = ["reflectance", "sun share", "mean n.s / plane", "n.s x share / plane", "light / plane", "RADIANCE / plane"]
    for lith in sorted({r["lith"] for r in res}):
        for k, name in enumerate(names, 1):
            print(f"\nlithology {lith}, {name}; footprint (m): " + " ".join(f"{x:7.3g}" for x in fps))
            for lo, hi in bins:
                s = [r for r in res if r["lith"] == lith and lo <= r["beta"] < hi]
                if s and not (lo < 0 and k in (3, 4)):
                    v = np.mean([[row[k] for row in r["rows"]] for r in s], 0)
                    if k == 6 and hi == -20 and np.abs(v - 1).max() > 0.06:
                        bad.append(f"lithology {lith}, face turned away: {np.abs(v - 1).max():.0%} off the plane's sky light")
                    if k == 6 and lo >= 8:
                        step, total = np.abs(v[1:] / v[:-1] - 1).max(), np.abs(v / v[0] - 1).max()
                        if step > 0.06 or total > 0.12:
                            bad.append(f"lithology {lith}, sun {lo} to {hi}: {step:.0%} in one step, {total:.0%} over all")
                    print(f"  sun {lo:4d} to {hi:3d} deg over the face, {len(s):2d} cases       " + " ".join(f"{x:7.3f}" for x in v))
    print("\n" + ("\n".join(["STEP " + b for b in bad]) or "light: no step above 6 %, no drift above 12 %"))
    if a.means:
        return bool(bad) and a.check
    print("\nhand-over, lithology 2: view averaged by 4 -> view from 4 times further. mean | contrast | correlation | dark share")
    for lo, hi in bins[2:]:
        s = [r for r in res if r["lith"] == 2 and lo <= r["beta"] < hi]
        if s:
            for q in range(len(fps) - 1):
                v = np.mean([r["hand"][q] for r in s], 0)
                print(f"  sun {lo:3d} to {hi:3d}: {v[0]:7.4f} -> {v[1]:7.4f} m | {v[2]:.3f} -> {v[3]:.3f} ({v[3] / v[2] - 1:+.1%}) | {v[4]:.3f} -> {v[5]:.3f} | {v[6]:.2f} | {v[7]:.3f} -> {v[8]:.3f}")
    print("\ncontrast of a view boxed to 1 2 4 8 16 32 64 pixels, lithology 2, sun 16 to 50 deg over the face")
    for fp in fps:
        s = [r["scale"][fp] for r in res if r["lith"] == 2 and 16 <= r["beta"] < 50]
        print(f"  {fp:7.4f} m: " + " ".join(f"{x:.3f}" for x in np.mean(s, 0)))
    return bool(bad) and a.check


# ---------------------------------------------------------------- cover
def st_uv(s):
    return np.where(s >= 0.5, (4 * s * s - 1) / 3, (1 - 4 * (1 - s) ** 2) / 3)


def pos(i, j, h=0.0):
    """ECEF of finest key (i, j) on face 4 (geodetic normal, lib.rs cube_key_f64)."""
    u, v = st_uv(np.asarray(i) / 2.0**32), st_uv(np.asarray(j) / 2.0**32)
    n = np.stack(np.broadcast_arrays(v, -1.0, -u), -1)
    n = n / np.linalg.norm(n, axis=-1, keepdims=True)
    e2 = 0.00669437999014
    N = 6378137.0 / np.sqrt(1 - e2 * n[..., 2] ** 2)
    return np.stack([(N + h) * n[..., 0], (N + h) * n[..., 1], (N * (1 - e2) + h) * n[..., 2]], -1), n


def key(lat, lon):
    la, lo = np.radians(lat), np.radians(lon)
    p = np.array([np.cos(la) * np.cos(lo), np.cos(la) * np.sin(lo), np.sin(la)])
    f = lambda u: 0.5 * np.sqrt(1 + 3 * u) if u >= 0 else 1 - 0.5 * np.sqrt(1 - 3 * u)
    return f(p[2] / p[1]) * 2.0**32, f(-p[0] / p[1]) * 2.0**32


def load_field():
    d = STW / "derived/geology/rock/v21q"
    idx = json.loads((d / "index.json").read_text())
    tables, slots, cells, base, slot_of = np.zeros((33, 6), np.uint32), [], [], 0, {}
    for l in idx["levels"]:
        b = (d / l["file"]).read_bytes()
        lv, n, _ = struct.unpack("<III", b[8:20])
        k = np.frombuffer(b, "<u4", 3 * n, 20).reshape(n, 3)
        lo, hi = k[:, 1:].min(0), k[:, 1:].max(0)
        s = np.full((hi[1] - lo[1] + 1, hi[0] - lo[0] + 1), 0xFFFFFFFF, np.uint32)
        s[k[:, 2] - lo[1], k[:, 1] - lo[0]] = base + np.arange(n)
        slot_of.update({(lv, int(p[1]), int(p[2])): base + q for q, p in enumerate(k)})
        tables[lv] = [k[0, 0], lo[0], lo[1], s.shape[1], s.shape[0], sum(map(len, slots))]
        slots.append(s.ravel())
        cells.append(np.frombuffer(b, "<u4", n * 4096, 20 + 12 * n))
        base += n
    b = (d / "M18.masks").read_bytes()
    lv, n, words = struct.unpack("<III", b[8:20])
    k = np.frombuffer(b, "<u4", 4 * n, 24).reshape(n, 4)
    mask_base = np.full(base, 0xFFFFFFFF, np.uint32)
    at = 0
    for f, i, j, c in k:
        mask_base[slot_of[(lv, int(i), int(j))]] = at
        at += int(c) * words
    masks = np.frombuffer(b, "<u4", at, 24 + 16 * n)
    ends = np.full((9, 4), 0.2, np.float32)
    ends[:, 3] = 0
    for q, name in enumerate(idx["lithology"]):
        if name in idx["end_members"]:
            ends[q] = [*idx["end_members"][name]["rgb"], 1]
    ends[0] = [*idx["conifer_canopy_rgb"], 1]
    none = np.full(base, 0xFFFFFFFF, np.uint32)
    return [tables, np.concatenate(slots), np.concatenate(cells), mask_base, masks, none, np.zeros(4, np.uint32)], ends


class Pages:
    def __init__(self, path, magic, head, lanes):
        b = np.memmap(path, np.uint8, "r")
        assert bytes(b[:8]) == magic
        self.lv, n, self.side = struct.unpack("<III", bytes(b[8:20]))
        d = np.frombuffer(bytes(b[20:20 + head * n]), "<u4").reshape(n, -1)
        self.dir = {tuple(map(int, r[:3])): q for q, r in enumerate(d)}
        self.lohi = d[:, 3:5].copy().view("<f4") if head > 12 else None
        self.mm = np.memmap(path, "<u2", "r", 20 + head * n, (n, self.side, self.side, lanes))

    def block(self, i0, j0, n):
        """Values of cells [i0, i0 + n) x [j0, j0 + n), nan where missing; rows j."""
        out = np.full((n, n, self.mm.shape[3]), np.nan, np.float32)
        b = (self.side - 64) // 2
        for pj in range(j0 // 64, (j0 + n - 1) // 64 + 1):
            for pi in range(i0 // 64, (i0 + n - 1) // 64 + 1):
                q = self.dir.get((4, pi, pj))
                if q is None:
                    continue
                v = self.mm[q, b:b + 64, b:b + 64].astype(np.float32)
                v = self.lohi[q, 0] + self.lohi[q, 1] * v if self.lohi is not None else v / 65535.0
                x, y = pi * 64 - i0, pj * 64 - j0
                xs, ys = slice(max(x, 0), min(x + 64, n)), slice(max(y, 0), min(y + 64, n))
                out[ys, xs] = v[ys.start - y:ys.stop - y, xs.start - x:xs.stop - x]
        return out


FPS = [0.3, 1.0, 2.0, 2.39, 3.4, 4.7, 4.9, 9.5, 19.0, 38.0, 60.0, 75.0, 78.0, 150.0, 300.0, 600.0]
SLOPES = [(0, 35), (35, 45), (45, 52), (52, 60), (60, 90)]
FIELD = None
CELLS, PX = 16, 64  # a tile: 16 level-18 cells, 64 pixels a side


def tile(job):
    """Same 64 x 64 ground points at every footprint: sums per slope class of (count, cover, albedo rgb, rho rgb)."""
    ci, cj = job
    field, ends, H, A = FIELD
    m = 64  # margin in 1.2 m cells, for the coarser normals
    n = CELLS * 32
    h = H.block(ci * 32 - m, cj * 32 - m, n + 2 * m)[..., 0]
    rho = A.block(ci, cj, CELLS)[..., :3]
    if not np.isfinite(h).all() or not np.isfinite(rho).all():
        return None
    S = 2.0**14
    ic, jc = (ci + CELLS / 2) * S, (cj + CELLS / 2) * S
    P0, up = pos(ic, jc, float(h.mean()))
    d = 4096.0
    ti = (pos(ic + d, jc)[0] - pos(ic - d, jc)[0]) / (2 * d)
    tj = (pos(ic, jc + d)[0] - pos(ic, jc - d)[0]) / (2 * d)
    gj, gi = np.gradient(h, 512.0)  # a level-23 cell is 512 key units
    G = np.linalg.inv(np.array([[ti @ ti, ti @ tj], [ti @ tj, tj @ tj]]))
    a, b = G[0, 0] * gi + G[0, 1] * gj, G[1, 0] * gi + G[1, 1] * gj
    grad = a[..., None] * ti + b[..., None] * tj
    at = m + ((np.arange(PX) + 0.5) * n / PX).astype(int)
    D = 1000.0
    f = np.zeros(1, FRAME)
    half = CELLS / 2 * S
    f["inv"][0] = [[*(ti * half), 0], [*(-tj * half), 0], [0, 0, 0, 0], [*(-D * up), 1]]
    cam = P0 + D * up
    f["dims"] = [PX, PX, 0, 0]
    f["key"] = [4, int(ic), int(jc), 1]
    t2 = np.linalg.inv(np.stack([ti, tj, up]).T)
    f["ji"][0, :3], f["jj"][0, :3] = t2[0], t2[1]
    f["up0"][0, :3] = up
    east = np.cross([0, 0, 1.0], up); east /= np.linalg.norm(east)
    dip, az = np.radians(52.7), np.radians(340.1)
    f["bed"][0, :3] = up * np.cos(dip) + (east * np.sin(az) + np.cross(up, east) * np.cos(az)) * np.sin(dip)
    f["cj"][0, :3] = [(ci * 7919) % 100000, (cj * 104729) % 100000, 0]
    fine = np.degrees(np.arctan(np.linalg.norm(grad[np.ix_(at, at)], axis=-1)))
    rk_rho = np.repeat(np.repeat(rho, PX // CELLS, 0), PX // CELLS, 1)
    out = np.zeros((2, len(FPS), len(SLOPES), 8))
    for mode in range(2):  # 0: the 1.2 m normal at every distance; 1: a normal averaged over 4 pixels, as the drawn mesh has
        for q, fp in enumerate(FPS):
            k = 1 if mode == 0 else int(min(2 ** round(np.log2(max(4 * fp / 1.2, 1))), 128))
            g = grad
            if k > 1:
                s = grad.shape[0] // k
                c = grad[:s * k, :s * k].reshape(s, k, s, k, 3).mean((1, 3))
                g = np.repeat(np.repeat(c, k, 0), k, 1)
            nn = up - g[np.ix_(np.minimum(at, g.shape[0] - 1), np.minimum(at, g.shape[0] - 1))]
            nn /= np.linalg.norm(nn, axis=-1, keepdims=True)
            tn = np.ones((PX, PX, 4), np.float32)
            tn[..., :3] = nn * 0.5 + 0.5
            f["cam"] = [*cam, fp / D]
            rock = call(2, 0, f, field=field, size=(PX, PX), normal=tn)
            t = np.zeros((PX * PX, 4, 4), np.float32)
            t[:, 0], t[:, 1, :3] = rock.reshape(-1, 4), rk_rho.reshape(-1, 3)
            # Rgba8Unorm
            t[:, 0] = np.round(t[:, 0] * 255) / 255
            u = call(1, PX * PX, f, tin=t, ends=ends).reshape(PX, PX, 2, 4)
            for z, (lo, hi) in enumerate(SLOPES):
                w = (fine >= lo) & (fine < hi)
                out[mode, q, z] += [w.sum(), rock[w][:, 0].sum(), *u[w][:, 0, :3].sum(0), *rk_rho[w].sum(0)]
    return out


def cover(a):
    global FIELD
    field, ends = load_field()
    FIELD = (field, ends, Pages(STW / "derived/terrain/v4/L23.pages", b"STWTPG01", 28, 1), Pages(STW / "derived/terrain/albedo/v4-june/A18.pages", b"STWAPG01", 12, 4))
    (i0, j0), (i1, j1) = key(40.625, -111.80), key(40.69, -111.72)
    lo, hi = np.minimum([i0, j0], [i1, j1]) // 2**14, np.maximum([i0, j0], [i1, j1]) // 2**14
    jobs = [(i, j) for i in range(int(lo[0]), int(hi[0]), CELLS) for j in range(int(lo[1]), int(hi[1]), CELLS)]
    if a.quick:
        jobs = jobs[::5]
    with mp.get_context("fork").Pool(a.jobs) as pool:
        res = [r for r in pool.imap_unordered(tile, jobs) if r is not None]
    s = np.sum(res, 0)
    print(f"{len(res)} of {len(jobs)} tiles on 1.2 m lidar, {s[0, 0, :, 0].sum():.0f} points; share of points by slope " + " ".join(f"{x:.3f}" for x in s[0, 0, :, 0] / s[0, 0, :, 0].sum()))
    for mode, name in enumerate(("1.2 m normal at every footprint", "normal averaged over 4 pixels")):
        print(f"\n{name}\nrock cover by the slope of the 1.2 m ground\nfootprint    all " + " ".join(f"{lo:3d}-{hi:2d}" for lo, hi in SLOPES) + " | mean albedo Y over the measured: all, by slope")
        for q, fp in enumerate(FPS):
            v, t = s[mode, q], s[mode, q].sum(0)
            y = lambda r: (r[2:5] @ LUM) / (r[5:8] @ LUM)
            print(f"{fp:8.2f}  {t[1] / t[0]:.3f} " + "  ".join(f"{r[1] / r[0]:.3f}"[:5] for r in v) + f" | {y(t):.3f}  " + " ".join(f"{y(r):.3f}" for r in v))
    if a.json:
        Path(a.json).write_text(json.dumps(s.tolist()))
    t = s.sum(2)
    share, y = t[..., 1] / t[..., 0], (t[..., 2:5] @ LUM) / (t[..., 5:8] @ LUM)
    off, tint = np.abs(share - share[:, :1]).max(), np.abs(y / y[:, :1] - 1).max()
    bad = off > 0.03 or tint > 0.05
    print(f"\nmost off the 0.3 m footprint: rock share {off:.3f} (0.03), albedo {tint:.1%} (5 %) {'FAIL' if bad else 'ok'}")
    return bad and a.check


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("what", choices=["light", "cover"])
    p.add_argument("--quick", action="store_true")
    p.add_argument("--check", action="store_true", help="exit 1 on a step (sun 8 degrees or more over the face)")
    p.add_argument("--means", action="store_true", help="light: only the means")
    p.add_argument("--shaders", default=str(L / "geology/shaders"))
    p.add_argument("--json")
    p.add_argument("--jobs", type=int, default=int(os.environ.get("JOBS", "8")))
    a = p.parse_args()
    build(a.shaders)
    raise SystemExit(int({"light": light, "cover": cover}[a.what](a) or 0))
