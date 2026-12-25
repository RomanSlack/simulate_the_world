// Test only: means of litter_floor() over a patch at a given pixel footprint.
#include "procgen.slang"
#include "litter_floor.slang"

struct Case
{
    float4 cover; // needles, leaves, twigs, footprint (units)
    float4 needle; // rgb, length
    float4 leaf;   // rgb, length
    uint4 at;      // lattice corner, form, step between samples (units / 256)
};
[[vk::binding(0, 0)]] StructuredBuffer<Case> cases;
[[vk::binding(1, 0)]] RWStructuredBuffer<uint> sums; // per case: cover, r, g, b x cover, and squares of cover x g; 1/1024 steps

[shader("compute")]
[numthreads(8, 8, 1)]
void mean_cs(uint3 id : SV_DispatchThreadID)
{
    Case c = cases[id.z];
    LitterIn i;
    uint2 q = id.xy * c.at.w;
    i.u = c.at.xy + (q >> 8u);
    i.sub = float2(q & 255u) / 256.0;
    i.foot = c.cover.w;
    i.needles = c.cover.x;
    i.leaves = c.cover.y;
    i.twigs = c.cover.z;
    i.needle_rgb = c.needle.rgb;
    i.needle_len = c.needle.w;
    i.leaf_rgb = c.leaf.rgb;
    i.leaf_len = c.leaf.w;
    i.leaf_form = c.at.z;
    LitterOut o = litter_floor(i);
    float3 v = o.rho * o.cover;
    float s[5] = { o.cover, v.r, v.g, v.b, v.g * v.g * 8.0 };
    [unroll] for (uint k = 0u; k < 5u; k++)
        InterlockedAdd(sums[id.z * 5u + k], uint(s[k] * 1024.0 + 0.5));
}
