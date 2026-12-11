// Parity kernel for procgen-core-0005/0006: gnoise and fbm on the GPU.
// params: [ls.x, ls.y, ls.z, ls.w, stream, base, mode, n_oct, vertex_spacing_w,
//          morph_bits, then n_oct x (w, amp_bits, transform)]
// Sample idx (global g = base + idx): h = pcg4d(g, 0x9e3779b9, 0x7f4a7c15, 0x51ed270b),
// face = h.x % 6, I = h.y, J = h.z, sub = (h.w & 0xffff, h.w >> 16) / 65536,
// w = 1 + g % 32. mode 0: gnoise at w; mode 1: fbm over the table; mode 2:
// gnoise at w on points pushed to face edges and corners (procgen-core-0007):
// sh = (h.w >> 8) & 31, I = h.y >> sh (inverted if h.w & 1), J = h.z >> sh if
// h.w & 2 (then inverted if h.w & 4), same sub.
// Output: 3 words per sample (value, d/dI, d/dJ as f32 bits).
#include "procgen.slang"

[[vk::binding(0, 0)]] StructuredBuffer<uint> params;
[[vk::binding(1, 0)]] RWStructuredBuffer<uint> noise_out;

[shader("compute")]
[numthreads(64, 1, 1)]
void noise_main(uint3 tid: SV_DispatchThreadID)
{
    uint nout, stride;
    noise_out.GetDimensions(nout, stride);
    uint idx = tid.x;
    if (idx * 3u + 2u >= nout) return;
    uint4 ls = uint4(params[0], params[1], params[2], params[3]);
    uint stream = params[4];
    uint g = params[5] + idx;
    uint4 h = pcg4d(uint4(g, 0x9e3779b9u, 0x7f4a7c15u, 0x51ed270bu));
    LatticePoint p;
    p.face = h.x % 6u;
    p.i = h.y;
    p.j = h.z;
    p.sub = float2(float(h.w & 0xffffu), float(h.w >> 16u)) * (1.0 / 65536.0);
    if (params[6] == 2u)
    {
        uint sh = (h.w >> 8u) & 31u;
        p.i = h.y >> sh;
        if ((h.w & 1u) != 0u) p.i = ~p.i;
        if ((h.w & 2u) != 0u) p.j = h.z >> sh;
        if ((h.w & 6u) == 6u) p.j = ~p.j;
    }
    float3 r;
    if (params[6] != 1u)
    {
        uint w = 1u + g % 32u;
        r = gnoise(p, w, noise_octave_seed(ls, w, stream));
    }
    else
    {
        r = float3(0.0, 0.0, 0.0);
        uint n_oct = params[7];
        uint vsw = params[8];
        float morph = asfloat(params[9]);
        for (uint o = 0u; o < n_oct; o++)
        {
            uint b = 10u + 3u * o;
            r += fbm_term(ls, p, params[b], asfloat(params[b + 1u]), params[b + 2u], vsw, morph, stream);
        }
    }
    noise_out[idx * 3u] = asuint(r.x);
    noise_out[idx * 3u + 1u] = asuint(r.y);
    noise_out[idx * 3u + 2u] = asuint(r.z);
}
