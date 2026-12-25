// Test kernels over the real rock shaders, compiled to C++ and run on the CPU (src/cpu_tests.rs).
// Nothing here repeats a rule of the shaders: each kernel only calls one function of them.

#include "rock.slang"
#include "rock_unmix.slang"

[[vk::binding(40, 0)]] StructuredBuffer<float4> tin;    // four per item
[[vk::binding(41, 0)]] RWStructuredBuffer<float4> tout; // four per item

float3 bits(uint3 h) { return float3(h >> 8u); }

LatticePoint3 lattice(float3 a, float3 b)
{
    LatticePoint3 q;
    q.p = int3(a);
    q.sub = b;
    return q;
}

// a: lattice point, log2 cell. b: normal, salt.
[shader("compute")]
[numthreads(1, 1, 1)]
void cell_main(uint3 id : SV_DispatchThreadID)
{
    float4 a = tin[4u * id.x], b = tin[4u * id.x + 1u];
    RfCell c = rf_cell(lattice(a.xyz, 0.5), 0.0, uint3(uint(a.w)), uint(b.w), 0.64, block_frame(), b.xyz);
    tout[4u * id.x] = float4(bits(c.h), c.d);
    tout[4u * id.x + 1u] = float4(c.dir, float(c.pair >> 8u));
}

// One level of blocks alone on a clean face. a: lattice point, level. b: normal, footprint.
// c: size, step, open, tilt. d: face, tone, lithology.
[shader("compute")]
[numthreads(1, 1, 1)]
void level_main(uint3 id : SV_DispatchThreadID)
{
    float4 a = tin[4u * id.x], b = tin[4u * id.x + 1u], c = tin[4u * id.x + 2u], d = tin[4u * id.x + 3u];
    float3 n = b.xyz;
    RfView x;
    x.n = n;
    x.sn = dot(F.sun.xyz, n);
    x.st = F.sun.xyz - x.sn * n;
    x.vn = 1.0;
    x.vt = 0.0;
    x.fall = normalize(F.up0.xyz - n * dot(F.up0.xyz, n));
    x.busy = 1.0;
    x.close = 1.0;
    x.fp = b.w;
    x.warp8 = 0.0;
    x.warp2 = 0.0;
    x.warp05 = 0.0;
    x.n2 = 0.0;
    x.n05 = 0.0;
    RfSum s;
    s.tilt = 0.0; s.nf = n; s.tone = 1.0; s.shade = 1.0; s.iron = 0.0; s.varnish = 0.0; s.edge_wet = 0.0; s.shatter = 1.0;
    RfLevel L = { c.x, c.y, c.z, c.w, d.x, d.y };
    rf_level(uint(a.w), L, lattice(a.xyz, 0.5), block_frame(), rf_palette(uint(d.z)), x, s);
    tout[4u * id.x] = float4(s.tilt, s.tone);
    tout[4u * id.x + 1u] = float4(s.nf, s.shade);
    tout[4u * id.x + 2u] = float4(s.iron, s.varnish, 0.0, 0.0);
}

// The material as the pass stores it: pixel (id, 0) of out_rock_albedo and out_rock_normal.
// a: camera-relative point, footprint. b: normal, lithology.
[shader("compute")]
[numthreads(1, 1, 1)]
void face_main(uint3 id : SV_DispatchThreadID)
{
    float4 a = tin[4u * id.x], b = tin[4u * id.x + 1u];
    rock_material(uint2(id.x, 0u), a.xyz, b.xyz, a.w, uint(b.w), false);
}

// a: margin, footprint. b: normal. c: camera-relative point. d: noise key (face, i, j).
[shader("compute")]
[numthreads(1, 1, 1)]
void cover_main(uint3 id : SV_DispatchThreadID)
{
    float4 a = tin[4u * id.x], b = tin[4u * id.x + 1u], c = tin[4u * id.x + 2u];
    tout[4u * id.x] = float4(outcrop_cover(a.x, c.xyz, b.xyz, a.y, asuint(tin[4u * id.x + 3u].xyz)), 0.0, 0.0, 0.0);
}

// The field at (level, face, i, j).
[shader("compute")]
[numthreads(1, 1, 1)]
void field_main(uint3 id : SV_DispatchThreadID)
{
    uint4 k = asuint(tin[4u * id.x]);
    Cell c = sample_level(k.x, k.y, k.zw);
    uint sh = 32u - k.x;
    float2 pos = float2((k.zw >> (sh - 12u)) & 4095u) / 256.0;
    float m = c.mask != NO_SLOT ? margin(c.mask, uint2(pos)) : 0.0;
    tout[4u * id.x] = float4(c.ok ? 1.0 : 0.0, c.f, float(c.lith), c.mask != NO_SLOT ? 1.0 : 0.0);
    tout[4u * id.x + 1u] = float4(m, cover_sample(k.x, k.y, k.zw), 0.0, 0.0);
    if (c.mask != NO_SLOT)
        tout[4u * id.x + 2u] = float4(mask_box(c.mask, pos, 1u), mask_box(c.mask, pos, 2u), mask_box(c.mask, pos, 3u), mask_box(c.mask, pos, 4u));
}

// a: geology.rock texel. b: terrain's albedo. c: rock end member. d: canopy end member.
[shader("compute")]
[numthreads(1, 1, 1)]
void unmix_main(uint3 id : SV_DispatchThreadID)
{
    float4 ends[9];
    for (uint k = 0u; k < 9u; ++k)
        ends[k] = tin[4u * id.x + 2u];
    ends[0] = tin[4u * id.x + 3u];
    RockMix r = rock_unmix(tin[4u * id.x], tin[4u * id.x + 1u].xyz, ends);
    tout[4u * id.x] = float4(r.a_rock, r.valid ? 1.0 : 0.0);
    tout[4u * id.x + 1u] = float4(r.a_rest, r.e);
    tout[4u * id.x + 2u] = float4(r.albedo, r.f);
    tout[4u * id.x + 3u] = float4(r.gap, r.stand_on_rock ? 1.0 : 0.0);
}
