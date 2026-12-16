// Parity kernel for procgen-core-0004: seed4 for keys of any length.
// params: [world_lo, world_hi, version, layer, n_words, stream_base]
// keys: n_words per item. Output: 5 words per item (seed4, bits of rand01(seed.x)).
// Stream of item idx = stream_base + (idx & 7). Keys of 3 and 5 words use the
// library fast paths; other lengths use the generic chunk loop.
#include "procgen.slang"

[[vk::binding(0, 0)]] StructuredBuffer<uint> params;
[[vk::binding(1, 0)]] StructuredBuffer<uint> keys;
[[vk::binding(2, 0)]] RWStructuredBuffer<uint> seeds_out;

[shader("compute")]
[numthreads(64, 1, 1)]
void seeds_main(uint3 tid: SV_DispatchThreadID)
{
    uint nk, stride;
    keys.GetDimensions(nk, stride);
    uint nw = params[4];
    uint idx = tid.x;
    if ((idx + 1u) * nw > nk) return;
    uint stream = params[5] + (idx & 7u);
    uint4 ls = seed_layer_state(uint2(params[0], params[1]), params[3], params[2], nw);
    uint b = idx * nw;
    uint4 s;
    if (nw == 3u)
    {
        s = seed4_cell(ls, uint3(keys[b], keys[b + 1u], keys[b + 2u]), stream);
    }
    else if (nw == 5u)
    {
        s = seed4_object(ls, uint3(keys[b], keys[b + 1u], keys[b + 2u]), keys[b + 3u], keys[b + 4u], stream);
    }
    else
    {
        s = ls;
        uint total = nw + 1u;
        for (uint k = 0u; k < total; k += 4u)
        {
            uint4 c = uint4(0u, 0u, 0u, 0u);
            for (uint lane = 0u; lane < 4u; lane++)
            {
                uint w = k + lane;
                c[lane] = (w < nw) ? keys[b + w] : ((w == nw) ? stream : 0u);
            }
            s = seed_absorb(s, c);
        }
        s = seed_finalize(s);
    }
    uint o = idx * 5u;
    seeds_out[o] = s.x;
    seeds_out[o + 1u] = s.y;
    seeds_out[o + 2u] = s.z;
    seeds_out[o + 3u] = s.w;
    seeds_out[o + 4u] = asuint(rand01(s.x));
}
