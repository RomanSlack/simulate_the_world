#!/usr/bin/env python3
"""The early ends in rock.slang (STW_ROCK_CHEAP) give the same cover as the full work, and how much they
save. Runs outcrop_cover, mask_box and sample_level's vote on the CPU (slangc to C++) over the measured
margins and cells. Usage: python3 cheap_check.py [rock data dir]. Exits 1 on a difference."""
import ctypes as C, os, struct, subprocess, sys, tempfile
from pathlib import Path
import numpy as np

L = Path(__file__).resolve().parents[2]
D = Path(sys.argv[1] if len(sys.argv) > 1 else os.environ.get("STW_DATA", "/data/stw") + "/derived/geology/rock/v21q")
SLANGC = os.environ.get("SLANGC", "/data/stw/tools/slang/2026.23.1/bin/slangc")
src = (L / "geology/shaders/rock.slang").read_text()


def fn(name):
    i = src.index(name)
    k, depth = src.index("{", i), 0
    for j in range(k, len(src)):
        depth += (src[j] == "{") - (src[j] == "}")
        if depth == 0:
            return src[i:j + 1] + (";\n" if name.startswith("struct") else "\n")


def count(text, sig, what):  # one more `what` per call
    i = text.index("{", text.index(sig))
    return text[:i + 1] + f" {what} += 1.0;" + text[i + 1:]


face = count((L / "geology/shaders/rockface.slang").read_text(), "RfCell rf_cell(", "g_cells")
kernel = """#include "procgen.slang"
[[vk::binding(0, 0)]] StructuredBuffer<float4> pts;
[[vk::binding(1, 0)]] RWStructuredBuffer<float4> res;
[[vk::binding(2, 0)]] StructuredBuffer<uint> rock_masks;
[[vk::binding(3, 0)]] StructuredBuffer<uint> quads;
static float g_cells, g_noise;
static bool g_cheap;
bool cheap() { return g_cheap; }
OctaveSeed3 qz_seed(uint slot) { OctaveSeed3 o; o.s = uint3(slot); o.off = uint3(slot); return o; }
#include "quartzite.slang"
FACE
struct FF { float4 cam_jsub; int4 cam_j; };
static const FF F = { float4(0.0), int4(0) };
static const float NOISE_AMP = 5.0;
static const uint NO_SLOT = 0xFFFFFFFFu;
static const uint MASK_WORDS = 33u;
float3x3 block_frame() { return float3x3(1, 0, 0, 0, 0.8, -0.6, 0, 0.6, 0.8); }
static uint g_quad;
uint rock_slot(uint level, uint face, int ci, int cj) { return 0u; }
uint rock_word(uint level, uint face, int ci, int cj) { return quads[g_quad * 4u + uint(cj & 1) * 2u + uint(ci & 1)]; }
""".replace("FACE", face) + "".join(map(fn, ("uint hash3(", ))) + count(fn("float value_noise("), "float value_noise(", "g_noise") + "".join(map(fn, ("struct Cell", "Cell sample_level(", "float edge_noise(", "float mask_box(", "float outcrop_cover("))) \
    .replace("rock_cells[slot * 4096u + (uint(ci.y) & 63u) * 64u + (uint(ci.x) & 63u)]", "rock_word(0u, 0u, ci.x, ci.y)").replace("rock_mask_base[slot]", "NO_SLOT") + """
[shader("compute")] [numthreads(8, 1, 1)]
void cover_main(uint3 id : SV_DispatchThreadID)
{
    uint n, st; pts.GetDimensions(n, st); if (id.x >= n) return;
    float4 a = pts[id.x]; // metres on a 30 degree slope, footprint, margin
    float3 p = float3(a.x, a.y * 0.866, a.y * 0.5);
    uint3 key = uint3(4u, uint2(int2(floor(p.xy / 0.002334)) + 1000000000));
    g_cheap = a.z < 0.0; g_cells = 0.0; g_noise = 0.0;
    float c = outcrop_cover(a.w, p, float3(0.0, -0.5, 0.866), abs(a.z), key);
    res[id.x] = float4(c, g_cells, g_noise, 0.0);
}
[shader("compute")] [numthreads(8, 1, 1)]
void box_main(uint3 id : SV_DispatchThreadID)
{
    uint n, st; pts.GetDimensions(n, st); if (id.x >= n) return;
    float4 a = pts[id.x]; // position in the cell, k, mask
    g_cheap = false; float x = mask_box(uint(a.w) * 33u, a.xy, uint(a.z));
    g_cheap = true; float y = mask_box(uint(a.w) * 33u, a.xy, uint(a.z));
    res[id.x] = float4(x, y, 0.0, 0.0);
}
[shader("compute")] [numthreads(8, 1, 1)]
void vote_main(uint3 id : SV_DispatchThreadID)
{
    uint n, st; pts.GetDimensions(n, st); if (id.x >= n) return;
    float4 a = pts[id.x]; // place in the quad of four cells (0..1 between their centres), seed
    g_quad = id.x; g_noise = 0.0;
    uint2 base = uint2(pcg3d(uint3(id.x, 1u, 2u)).xy >> 16u) * 2u;
    uint2 ij = (base << 14u) + uint2((a.xy + 0.5) * 16384.0);
    g_cheap = false; Cell x = sample_level(18u, 4u, ij); float full = g_noise; g_noise = 0.0;
    g_cheap = true; Cell y = sample_level(18u, 4u, ij);
    res[id.x] = float4(float(x.lith), float(y.lith), full, g_noise);
}"""
libs = {}
with tempfile.TemporaryDirectory() as t:
    Path(t, "k.slang").write_text(kernel)
    inc = [x for d in ("geology/shaders", "materials/shaders/include", "procgen-core/shaders") for x in ("-I", str(L / d))]
    for e in ("cover_main", "box_main", "vote_main"):
        r = subprocess.run([SLANGC, "k.slang", "-target", "cpp", "-entry", e, "-stage", "compute", "-matrix-layout-column-major", *inc, "-o", e + ".cpp"], cwd=t, capture_output=True, text=True)
        if r.returncode:
            sys.exit(r.stderr)
        subprocess.run(["g++", "-O2", "-std=c++17", "-w", "-shared", "-fPIC", "-I", str(Path(SLANGC).parents[1] / "include"), e + ".cpp", "-o", e + ".so"], cwd=t, check=True)
        libs[e] = getattr(C.CDLL(f"{t}/{e}.so"), e)


def run(entry, p, *bufs):
    p = np.ascontiguousarray(p, np.float32)
    r = np.zeros_like(p)
    args = [v for a in (p, r, *bufs) for v in (a.ctypes.data, a.size if a.ndim == 1 else len(a))]
    libs[entry]((C.c_uint32 * 6)(0, 0, 0, len(p) // 8, 1, 1), None, (C.c_void_p * len(args))(*args))
    return r


b = np.memmap(D / "M18.masks", np.uint8, "r")
_, pages, words = struct.unpack("<III", bytes(b[8:20]))
o = 24 + 16 * pages
count_ = int(np.frombuffer(bytes(b[24:o]), "<u4").reshape(-1, 4)[:, 3].sum())
m = np.frombuffer(b, "<u4", count_ * words, o).reshape(-1, words)
rng, n = np.random.default_rng(1), 200_000
bad = False
c, q = rng.integers(0, count_, n), rng.integers(0, 256, n)
code = (m[c, q // 8] >> (4 * (q % 8)).astype(np.uint32)) & 15
flat = (code.astype(float) - 7.5) * 2 + m[c, 32].copy().view("<f4")
for name, add in (("slope", 0.0), ("wall", 24.0)):
    for fp in (0.02, 0.1, 0.3, 0.8, 1.5, 2.3, 4.5):
        p = np.c_[rng.uniform(-900, 900, (n, 2)), np.full(n, fp), flat + add]
        x = run("cover_main", p)
        p[:, 2] *= -1
        y = run("cover_main", p)
        diff = np.abs(x[:, 0] - y[:, 0]).max()
        bad |= diff > 0
        print(f"{name} footprint {fp:4} m: largest difference {diff:.6f}; blocks per pixel {x[:, 1].mean():.2f} -> {y[:, 1].mean():.2f}, noises {x[:, 2].mean():.2f} -> {y[:, 2].mean():.2f}")
some = m[:: max(count_ // 4000, 1)].copy()
for k in (1, 2, 3):
    p = np.c_[rng.uniform(0, 16, (n, 2)), np.full(n, k), rng.integers(0, len(some), n)]
    r = run("box_main", p, some.reshape(-1))
    bad |= (r[:, 0] != r[:, 1]).any()
    print(f"box of 2^{k}: {(r[:, 0] != r[:, 1]).sum()} of {n} differ")
# quads of real neighbours, one cell apart inside a page
h = (D / "R18.pages").read_bytes()
_, np_, pg = struct.unpack("<III", h[8:20])
w = np.frombuffer(h, "<u4", np_ * pg * pg, 20 + 12 * np_).reshape(np_, pg, pg)
s, y, x = rng.integers(0, np_, n), rng.integers(0, pg // 2, n) * 2, rng.integers(0, pg // 2, n) * 2
quad = np.stack([w[s, y, x], w[s, y, x + 1], w[s, y + 1, x], w[s, y + 1, x + 1]], 1)
p = np.c_[rng.uniform(0, 1, (n, 2)), np.zeros((n, 2))]
r = run("vote_main", p, some.reshape(-1), np.ascontiguousarray(quad).reshape(-1))
bad |= (r[:, 0] != r[:, 1]).any()
rock = (quad & 255).any(1)
print(f"vote: {(r[:, 0] != r[:, 1]).sum()} of {n} differ; noises per pixel {r[:, 2].mean():.2f} -> {r[:, 3].mean():.2f}, near rock {r[rock, 2].mean():.2f} -> {r[rock, 3].mean():.2f}")
sys.exit(bool(bad))
