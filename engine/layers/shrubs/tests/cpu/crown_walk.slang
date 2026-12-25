// Runs crown_walk.slang and veg_aggregate.slang on the CPU (tests/crown_walk.rs): the same text the
// shader compiles, with the frame's few inputs as globals and patches that hold everywhere.
#include "procgen.slang"
#include "../../../materials/shaders/include/veg_aggregate.slang"

struct Frame { float4 crown; uint4 crown_seed; };
static const Frame F = { float4(2.0, 9.0, 0.0, 0.0), uint4(11u, 22u, 33u, 1u) };
static const float4 H_CLASS = float4(1.3, 2.5, 4.5, 9.0);
static const float SAGE_H_M = 0.85;
struct Patch { float zn; float3 gzn; float zt; float spread; };
float patch_prob(Patch pa, float3 q) { return 1.0; }
float4 patch_noise(float3 q, float foot, out float keep) { keep = 0.0; return float4(0.0, 0.0, 0.0, 0.0); }
float3 lattice_at(float3 q) { return q; }
#include "../../shaders/crown_walk.slang"

static const int3 AT = int3(-460000000, -1150000000, 1058000000); // a camera near Salt Lake City, 2^-8 m

Patch everywhere()
{
    Patch p;
    p.zn = 0.0; p.gzn = float3(0.0, 0.0, 0.0); p.zt = -10.0; p.spread = 1.0;
    return p;
}

// The crown of cell AT / 512 + (i, j, k): base, height, radius (0: none), hash.
export __extern_cpp void crown_at(int i, int j, int k, float3 n, float r, float3 cum, float hbar, out float3 base, out float2 hr, out uint3 id)
{
    int3 c0 = AT >> 9, d = int3(i, j, k);
    Crown c;
    bool grows = crown_of(c0 + d, float3((c0 << 9) - AT) / 256.0 + float3(d) * 2.0, float3(0.0, 0.0, 0.0), n, r, cum, hbar, everywhere(), float3(0.0, 0.0, 0.0), false, c);
    base = c.base;
    hr = float2(c.h, grows ? c.r : 0.0);
    id = c.hs;
}
export __extern_cpp float walk(float3 x, float3 l, float3 n, float r, float3 cum, float hbar, float hmax, float foot)
{
    return sun_left(AT, float3(0.0, 0.0, 0.0), float3(0.0, 0.0, 0.0), x, l, n, r, cum, hbar, hmax, everywhere(), foot, false);
}
export __extern_cpp float passes(float3 x, float3 l, float3 n, float3 base, float h, float r, float foot) { return crown_passes(x, l, n, base, h, r, foot); }
// Far terms: visible ground, its sunlit share, the crowns' direct light, their sky.
export __extern_cpp float4 far_terms(float c_in, float3 form, float3 v, float3 l, float3 n)
{
    VegView w = veg_view(c_in, form, v, l, n, n);
    return float4(w.gv, pow(max(w.kg / w.gv, 1e-6), crown_opacity()), crown_direct(w, c_in, v, l, n), crown_sky(w, c_in));
}
export __extern_cpp float open_at(float z, float c, float s) { return crown_open(z, c, s); }
export __extern_cpp float point_light(float lit, float facing, float open) { return crown_point(lit, facing, open); }
