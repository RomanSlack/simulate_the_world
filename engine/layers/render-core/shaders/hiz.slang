// render.hiz: the farthest depth of every 2 to 64 pixel block of vis.depth, in one dispatch.
// Same reduction as hzb_build in cull.slang, from a depth texture instead of vis.buffer.
// Depth is reversed Z, so the farthest is the smallest, and sky (0) hides nothing.

#include "hiz_test.slang"

[[vk::binding(0, 0)]] Texture2D<float> depth;
[[vk::binding(1, 0)]] RWStructuredBuffer<uint> hiz_out;

groupshared uint lds[256];

[shader("compute")]
[numthreads(256, 1, 1)]
void hiz_build(uint3 gid : SV_GroupID, uint li : SV_GroupIndex)
{
    uint2 size;
    depth.GetDimensions(size.x, size.y);
    if (li == 0u && gid.x + gid.y == 0u)
    {
        hiz_out[0] = size.x;
        hiz_out[1] = size.y;
    }
    uint2 t = uint2(li & 15u, li >> 4u);
    uint2 base = gid.xy * 64u + t * 4u;
    uint w1 = hiz_width(size.x, 1u);
    uint m2 = 0xffffffffu;
    [unroll] for (uint q = 0u; q < 4u; q++)
    {
        uint2 at = base + 2u * uint2(q & 1u, q >> 1u);
        uint m = 0xffffffffu;
        if (all(at < size))
        {
            [unroll] for (uint p = 0u; p < 4u; p++)
                m = min(m, asuint(depth.Load(int3(min(at + uint2(p & 1u, p >> 1u), size - 1u), 0))));
            hiz_out[2u + (at.y >> 1u) * w1 + (at.x >> 1u)] = m;
        }
        m2 = min(m2, m);
    }
    if (all(base < size))
        hiz_out[hiz_offset(size, 2u) + (base.y >> 2u) * hiz_width(size.x, 2u) + (base.x >> 2u)] = m2;
    lds[li] = m2;
    GroupMemoryBarrierWithGroupSync();
    [unroll] for (uint k = 3u; k <= 6u; k++)
    {
        uint n = 16u >> (k - 2u); // blocks per side of this level in the tile
        uint m = 0xffffffffu;
        if (t.x < n && t.y < n)
        {
            uint s = t.y * 32u + t.x * 2u;
            m = min(min(lds[s], lds[s + 1u]), min(lds[s + 16u], lds[s + 17u]));
            uint2 at = gid.xy * n + t;
            if (all((at << k) < size))
                hiz_out[hiz_offset(size, k) + at.y * hiz_width(size.x, k) + at.x] = m;
        }
        GroupMemoryBarrierWithGroupSync();
        if (t.x < n && t.y < n)
            lds[t.y * 16u + t.x] = m;
        GroupMemoryBarrierWithGroupSync();
    }
}

// Tests only (tests/hiz.rs): hiz_hides for a list of spheres.
[[vk::binding(2, 0)]] StructuredBuffer<uint> hiz;
[[vk::binding(3, 0)]] StructuredBuffer<float4> spheres; // 4 rows of view_proj, then (centre, radius)
[[vk::binding(4, 0)]] RWStructuredBuffer<uint> hidden;

[shader("compute")]
[numthreads(64, 1, 1)]
void hiz_probe(uint3 id : SV_DispatchThreadID)
{
    uint n, stride;
    hidden.GetDimensions(n, stride);
    if (id.x >= n)
        return;
    float4x4 m = float4x4(spheres[0], spheres[1], spheres[2], spheres[3]);
    float4 s = spheres[4u + id.x];
    hidden[id.x] = hiz_hides(hiz, m, s.xyz, s.w) ? 1u : 0u;
}
