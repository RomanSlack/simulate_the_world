// Parity kernel for procgen-core-0009: gnoise3 and fbm3 on the GPU.
// params: [ls.x, ls.y, ls.z, ls.w, stream, base, mode, n_oct, vertex_spacing_w,
//          morph_bits, then n_oct x (w, amp_bits, transform)]
// Sample idx (global g = base + idx): h = pcg4d(g, 0x3c6ef372, 0xa54ff53a, 0x510e527f),
// p = int3(h.xyz), sub = ((h.w >> 0, 10, 20) & 0x3ff) / 1024, w = 1 + g % 32
// (tests/common sample_point3). mode 0: gnoise3 at w; mode 1: fbm3 over the table.
// Output: 4 words per sample (value, d/dx, d/dy, d/dz as f32 bits).
#include "procgen.slang"

[[vk::binding(0, 0)]] StructuredBuffer<uint> params;
[[vk::binding(1, 0)]] RWStructuredBuffer<uint> noise_out;

[shader("compute")]
[numthreads(64, 1, 1)]
void noise3_main(uint3 tid: SV_DispatchThreadID)
{
    uint nout, stride;
    noise_out.GetDimensions(nout, stride);
    uint idx = tid.x;
    if (idx * 4u + 3u >= nout) return;
    uint4 ls = uint4(params[0], params[1], params[2], params[3]);
    uint stream = params[4];
    uint g = params[5] + idx;
    uint4 h = pcg4d(uint4(g, 0x3c6ef372u, 0xa54ff53au, 0x510e527fu));
    LatticePoint3 p;
    p.p = asint(h.xyz);
    p.sub = float3(float(h.w & 0x3ffu), float((h.w >> 10u) & 0x3ffu), float((h.w >> 20u) & 0x3ffu)) * (1.0 / 1024.0);
    float4 r;
    if (params[6] == 0u)
    {
        uint w = 1u + g % 32u;
        r = gnoise3(p, w, noise3_octave_seed(ls, w, stream));
    }
    else
    {
        r = float4(0.0, 0.0, 0.0, 0.0);
        uint n_oct = params[7];
        uint vsw = params[8];
        float morph = asfloat(params[9]);
        for (uint o = 0u; o < n_oct; o++)
        {
            uint b = 10u + 3u * o;
            r += fbm3_term(ls, p, params[b], asfloat(params[b + 1u]), params[b + 2u], vsw, morph, stream);
        }
    }
    noise_out[idx * 4u] = asuint(r.x);
    noise_out[idx * 4u + 1u] = asuint(r.y);
    noise_out[idx * 4u + 2u] = asuint(r.z);
    noise_out[idx * 4u + 3u] = asuint(r.w);
}
