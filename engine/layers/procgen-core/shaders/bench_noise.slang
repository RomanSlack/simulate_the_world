// Throughput microbench for procgen-core-0004/0005 (timed through tools/gpu-lock).
// params: [ls.x, ls.y, ls.z, ls.w, mode, n_oct, then n_oct x (w, amp_bits, transform)]
// mode 0: fbm over the table at one point per thread (vertex_spacing_w 0, morph 1).
// mode 1: a dependent chain of 64 seed4_cell calls per thread.
// mode 2: fbm3 (3D planet-fixed noise, procgen-core-0009) over the table at
// one point per thread, octave seeds per octave per point as in mode 0.
// Writes one word per thread so nothing is optimized away.
#include "procgen.slang"

[[vk::binding(0, 0)]] StructuredBuffer<uint> params;
[[vk::binding(1, 0)]] RWStructuredBuffer<uint> bench_out;

[shader("compute")]
[numthreads(64, 1, 1)]
void bench_main(uint3 tid: SV_DispatchThreadID)
{
    uint idx = tid.x + tid.y * 65535u * 64u;
    uint4 ls = uint4(params[0], params[1], params[2], params[3]);
    if (params[4] == 0u)
    {
        LatticePoint p;
        p.face = idx % 6u;
        p.i = idx * 2654435761u;
        p.j = (idx >> 11u) * 40503u + 12345u;
        p.sub = float2(0.25, 0.75);
        float3 r = float3(0.0, 0.0, 0.0);
        uint n_oct = params[5];
        for (uint o = 0u; o < n_oct; o++)
        {
            uint b = 6u + 3u * o;
            r += fbm_term(ls, p, params[b], asfloat(params[b + 1u]), params[b + 2u], 0u, 1.0, 0u);
        }
        bench_out[idx] = asuint(r.x + r.y + r.z);
    }
    else if (params[4] == 2u)
    {
        LatticePoint3 p;
        p.p = asint(uint3(idx * 2654435761u, (idx >> 11u) * 40503u + 12345u, idx * 97u + 0x40000000u));
        p.sub = float3(0.25, 0.75, 0.5);
        float4 r = float4(0.0, 0.0, 0.0, 0.0);
        uint n_oct = params[5];
        for (uint o = 0u; o < n_oct; o++)
        {
            uint b = 6u + 3u * o;
            r += fbm3_term(ls, p, params[b], asfloat(params[b + 1u]), params[b + 2u], 0u, 1.0, 0u);
        }
        bench_out[idx] = asuint(r.x + r.y + r.z + r.w);
    }
    else
    {
        uint4 s = uint4(idx, 0u, idx >> 7u, 0u);
        for (uint k = 0u; k < 64u; k++)
            s = seed4_cell(ls, s.xyz, s.w);
        bench_out[idx] = s.x ^ s.y ^ s.z ^ s.w;
    }
}
