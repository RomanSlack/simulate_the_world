#!/usr/bin/env python3
"""Does the drawn rock cover keep the masks' share? Runs rock.slang's own outcrop_cover on the CPU
(slangc to C++) over margins sampled from the measured masks, without the wall term; the same for
the cells without a mask (share_margin); and is the border between any two rocks ragged (sample_level)?
Usage: python3 cover_share.py [rock data dir]; needs slangc ($SLANGC) and g++. Exits 1 if it does not."""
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
            return src[i:j + 1] + "\n"


kernel = """#include "procgen.slang"
[[vk::binding(0, 0)]] StructuredBuffer<float4> pts;
[[vk::binding(1, 0)]] RWStructuredBuffer<float4> res;
[[vk::binding(2, 0)]] StructuredBuffer<uint> rock_cells;
[[vk::binding(3, 0)]] StructuredBuffer<uint> rock_mask_base;
static const uint NO_SLOT = 0xFFFFFFFFu, MASK_WORDS = 33u;
uint rock_slot(uint level, uint face, int ci, int cj) { return 0u; }
OctaveSeed3 qz_seed(uint slot) { OctaveSeed3 o; o.s = uint3(slot); o.off = uint3(slot); return o; }
#include "quartzite.slang"
#include "rockface.slang"
struct FF { float4 cam_jsub; int4 cam_j; };
static const FF F = { float4(0.0), int4(0) };
static const float NOISE_AMP = 5.0;
float3x3 block_frame() { return float3x3(1, 0, 0, 0, 0.8, -0.6, 0, 0.6, 0.8); }
""" + "".join(map(fn, ("uint hash3(", "float value_noise(", "float edge_noise(", "float outcrop_cover(", "float share_margin(", "uint rock_word(", "struct Cell"))) + ";\n" + fn("Cell sample_level(") + """
[shader("compute")] [numthreads(8, 1, 1)]
void cover_main(uint3 id : SV_DispatchThreadID)
{
    uint n, st; pts.GetDimensions(n, st); if (id.x >= n) return;
    float4 a = pts[id.x]; // metres on a 30 degree slope, footprint, margin (footprint < 0: cell fraction)
    if (a.z == 0.0) // cell and position in it: the rock type there
    {
        uint2 ij = (uint2(a.xy) << 14u) | uint2(uint(a.w * 16384.0), 8192u);
        res[id.x] = float4(sample_level(18u, 4u, ij).lith & 15u);
        return;
    }
    if (a.z < 0.0) { a.w = share_margin(a.w); a.z = -a.z; }
    float3 p = float3(a.x, a.y * 0.866, a.y * 0.5);
    uint3 key = uint3(4u, uint2(int2(floor(p.xy / 0.002334)) + 1000000000));
    res[id.x] = float4(outcrop_cover(a.w, p, float3(0.0, -0.5, 0.866), a.z, key));
}"""
with tempfile.TemporaryDirectory() as t:
    Path(t, "k.slang").write_text(kernel)
    inc = [x for d in ("geology/shaders", "materials/shaders/include", "procgen-core/shaders") for x in ("-I", str(L / d))]
    subprocess.run([SLANGC, "k.slang", "-target", "cpp", "-entry", "cover_main", "-stage", "compute", "-matrix-layout-column-major", *inc, "-o", "k.cpp"], cwd=t, check=True, stderr=subprocess.DEVNULL)
    subprocess.run(["g++", "-O2", "-std=c++17", "-w", "-shared", "-fPIC", "-I", str(Path(SLANGC).parents[1] / "include"), "k.cpp", "-o", "k.so"], cwd=t, check=True)
    lib = C.CDLL(t + "/k.so")

cells, base = np.zeros(4096, "<u4"), np.full(1, 0xFFFFFFFF, "<u4")


def run(p):
    r = np.zeros_like(p)
    g = (C.c_void_p * 8)(p.ctypes.data, len(p), r.ctypes.data, len(p), cells.ctypes.data, 4096, base.ctypes.data, 1)
    lib.cover_main((C.c_uint32 * 6)(0, 0, 0, len(p) // 8, 1, 1), None, g)
    return r[:, 0]


b = np.memmap(D / "M18.masks", np.uint8, "r")
_, pages, words = struct.unpack("<III", bytes(b[8:20]))
o = 24 + 16 * pages
count = int(np.frombuffer(bytes(b[24:o]), "<u4").reshape(-1, 4)[:, 3].sum())
m = np.frombuffer(b, "<u4", count * words, o).reshape(-1, words)
rng, n = np.random.default_rng(1), 200_000
c, q = rng.integers(0, count, n), rng.integers(0, 256, n)
code = (m[c, q // 8] >> (4 * (q % 8)).astype(np.uint32)) & 15
v = (code.astype(float) - 7.5) * 2 + m[c, 32].copy().view("<f4")
want, bad = (v > 0).mean(), False
print(f"measured share {want:.3f} ({count} masks)")
for fp in (0.1, 0.3, 0.8, 1.5, 2.3):
    p = np.c_[rng.uniform(-900, 900, (n, 2)), np.full(n, fp), v].astype(np.float32)
    r = run(p)
    got, soil = r.mean(), r[v < -6].mean()
    ok = abs(got / want - 1) < 0.10 and soil < 0.03
    bad |= not ok
    print(f"footprint {fp} m: drawn {got:.3f}, on ground 6 degrees or more below the threshold {soil:.3f} {'ok' if ok else 'FAIL'}")

b = np.memmap(D / "R18.pages", np.uint8, "r")
w = np.frombuffer(b, "<u4", offset=20 + 12 * struct.unpack("<I", bytes(b[12:16]))[0])
f = (w[((w & 255) > 0) & ((w >> 8 & 0xFFFF) == 0xFFFF)] & 255) / 255.0
for fp in (0.1, 0.8, 2.3):
    v = rng.choice(f, n)
    got = run(np.c_[rng.uniform(-900, 900, (n, 2)), np.full(n, -fp), v].astype(np.float32)).mean()
    ok = abs(got / v.mean() - 1) < 0.15  # the block spread changes with the footprint
    bad |= not ok
    print(f"cells without a mask, footprint {fp} m: field {v.mean():.3f}, drawn {got:.3f} {'ok' if ok else 'FAIL'}")

# two rocks side by side: where the border lies between the cell centres, 512 rows of 64 points
i, j = np.repeat(rng.integers(0, 4096, 512) * 64 + 31, 64), np.repeat(rng.integers(0, 1 << 18, 512), 64)
x = np.tile((np.arange(64) + 0.5) / 64, 512) + 0.5
p = np.c_[i + (x >= 1), j, np.zeros(len(x)), x % 1].astype(np.float32)
for lo in range(1, 8):
    for hi in range(lo + 1, 8):
        cells[:] = np.where(np.arange(4096) % 64 < 32, lo, hi) << 24
        std = (run(p).reshape(512, 64) == lo).mean(1).std()
        if std < 0.05:
            bad = True
            print(f"rocks {lo} and {hi}: straight border (spread {std:.3f} of a cell) FAIL")
sys.exit(bad)
