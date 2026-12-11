// render-core-0005: GPU culling of cluster instances, frustum plus two-pass Hi-Z
// occlusion (Karis et al., "Nanite: A Deep Dive", SIGGRAPH 2021).
//
//   cull_main  test every candidate against the frustum, then against the previous
//              frame's Hi-Z pyramid (reprojected with prev_view_proj). Visible clusters
//              go to the main list (drawn first); occluded ones to `occluded`.
//   hzb_build  min-depth pyramid (levels 1..6) of vis.buffer after the main draw.
//   cull_post  retest `occluded` against this frame's pyramid; the survivors go to the
//              post list (drawn second, depth loaded).
//
// The post test is against depth that is really in this frame (the main draw), and
// adding the post draw only brings surfaces closer, so a cluster the post test rejects
// is hidden in the final image too: no false negatives whatever the previous frame
// held. The previous pyramid only decides how much lands in the post draw.
//
// Depth is reversed Z (larger is closer); the pyramid stores the minimum (farthest) of
// each block as float bits (uint order equals float order for depth >= 0); empty
// pixels are 0, so nothing is ever hidden behind sky.

#include "common.slang"

struct CullUniforms
{
    float4x4 view_proj;      // this frame, camera-relative
    float4x4 prev_view_proj; // the frame the pyramid was built in, applied to this frame's camera-relative positions
    uint2 size;              // render resolution
    uint candidate_count;
    uint mode;               // 0 draw all (brute force), 1 frustum, 2 frustum + occlusion
    uint hzb_valid;          // 0: the pyramid holds no previous frame (first frame, camera cut)
    uint max_visible;        // capacity of each visible list
    uint _pad0;
    uint _pad1;
};

// Status per candidate (cull.status), for statistics and the debug view.
static const uint STATUS_FRUSTUM = 1u;     // outside the frustum
static const uint STATUS_DRAWN_MAIN = 2u;  // visible against the previous pyramid
static const uint STATUS_DRAWN_POST = 3u;  // hidden in the previous pyramid, visible in this one
static const uint STATUS_OCCLUDED = 4u;    // hidden in both pyramids
static const uint STATUS_OVERFLOW = 5u;    // visible but the list was full (must stay 0)

static const uint HZB_LEVELS = 6u;
// Bounds are inflated by this factor so rounding in the projected box can never put a
// rasterized fragment in front of the box's nearest depth.
static const float RADIUS_SCALE = 1.001;

[[vk::binding(0, 0)]] ConstantBuffer<CullUniforms> cu;
[[vk::binding(1, 0)]] StructuredBuffer<float4> anchors;
[[vk::binding(2, 0)]] StructuredBuffer<ClusterHeader> clusters;
[[vk::binding(3, 0)]] StructuredBuffer<uint> candidates;
[[vk::binding(4, 0)]] StructuredBuffer<uint> hzb;
[[vk::binding(5, 0)]] RWStructuredBuffer<uint> draw_args;  // [384, instance count, 0, 0] of the list this pass fills
[[vk::binding(6, 0)]] RWStructuredBuffer<uint> visible;    // the list this pass fills
[[vk::binding(7, 0)]] RWStructuredBuffer<uint> occluded;   // candidate indices hidden in the previous pyramid
[[vk::binding(8, 0)]] RWStructuredBuffer<uint> counters;   // [0] occluded count
[[vk::binding(9, 0)]] RWStructuredBuffer<uint> post_args;  // [groups, 1, 1] for cull_post (main only)
[[vk::binding(10, 0)]] RWStructuredBuffer<uint> status;
[[vk::binding(11, 0)]] StructuredBuffer<uint2> vis;        // x = ids, y = depth bits
[[vk::binding(12, 0)]] RWStructuredBuffer<uint> hzb_out;

uint level_width(uint k) { return (cu.size.x + (1u << k) - 1u) >> k; }
uint level_height(uint k) { return (cu.size.y + (1u << k) - 1u) >> k; }

// Offset of level k (1-based) in the pyramid buffer.
uint level_offset(uint k)
{
    uint off = 0u;
    for (uint j = 1u; j < k; j++)
        off += level_width(j) * level_height(j);
    return off;
}

float3 cluster_center(ClusterHeader h)
{
    return anchors[h.anchor_slot].xyz + float3(h.center_x, h.center_y, h.center_z);
}

bool in_frustum(float4x4 m, float3 c, float r)
{
    // Side planes and the near plane (z <= w) of a reversed-Z infinite projection. Row 2
    // alone has no xyz (S1's NaN plane); row 3 minus row 2 is the near plane.
    float4 planes[5] = { m[3] + m[0], m[3] - m[0], m[3] + m[1], m[3] - m[1], m[3] - m[2] };
    for (uint i = 0u; i < 5u; i++)
    {
        float4 p = planes[i];
        if (dot(p.xyz, c) + p.w < -r * length(p.xyz))
            return false;
    }
    return true;
}

// True when the cube around the sphere (c, r) is behind the pyramid in projection m.
// Conservative: anything not clearly hidden (crossing the near plane, too large, off
// screen) is visible.
bool hidden(float4x4 m, float3 c, float r)
{
    float4 cc = mul(m, float4(c, 1.0));
    float4 dx = float4(m[0][0], m[1][0], m[2][0], m[3][0]) * r;
    float4 dy = float4(m[0][1], m[1][1], m[2][1], m[3][1]) * r;
    float4 dz = float4(m[0][2], m[1][2], m[2][2], m[3][2]) * r;
    float2 lo = float2(1e30, 1e30);
    float2 hi = float2(-1e30, -1e30);
    float zmax = 0.0;
    for (uint k = 0u; k < 8u; k++)
    {
        float4 p = cc + ((k & 1u) != 0u ? dx : -dx) + ((k & 2u) != 0u ? dy : -dy) + ((k & 4u) != 0u ? dz : -dz);
        if (p.w <= 0.0)
            return false;
        float3 n = p.xyz / p.w;
        lo = min(lo, n.xy);
        hi = max(hi, n.xy);
        zmax = max(zmax, n.z);
    }
    if (zmax >= 1.0)
        return false; // reaches the near plane
    float2 sz = float2(cu.size);
    // Screen rectangle in pixels (y down). Pixel centres covered by the box lie in
    // [floor(lo), floor(hi)].
    float x0 = (lo.x * 0.5 + 0.5) * sz.x;
    float x1 = (hi.x * 0.5 + 0.5) * sz.x;
    float y0 = (0.5 - hi.y * 0.5) * sz.y;
    float y1 = (0.5 - lo.y * 0.5) * sz.y;
    if (x1 < 0.0 || y1 < 0.0 || x0 >= sz.x || y0 >= sz.y)
        return false;
    int2 a = clamp(int2(floor(float2(x0, y0))), int2(0, 0), int2(cu.size) - 1);
    int2 b = clamp(int2(floor(float2(x1, y1))), int2(0, 0), int2(cu.size) - 1);
    uint extent = uint(max(b.x - a.x, b.y - a.y)) + 1u;
    // Smallest level whose texels are at least as large as the rectangle: it then
    // touches at most 2 x 2 texels.
    uint lv = 1u;
    while ((1u << lv) < extent)
        lv++;
    if (lv > HZB_LEVELS)
        return false;
    uint w = level_width(lv);
    uint off = level_offset(lv);
    uint2 t0 = uint2(a) >> lv;
    uint2 t1 = uint2(b) >> lv;
    uint far = 0xffffffffu;
    for (uint ty = t0.y; ty <= t1.y; ty++)
        for (uint tx = t0.x; tx <= t1.x; tx++)
            far = min(far, hzb[off + ty * w + tx]);
    return asuint(zmax) < far;
}

void append_visible(uint cluster, uint candidate, uint drawn_status)
{
    uint slot;
    InterlockedAdd(draw_args[1], 1u, slot);
    if (slot < cu.max_visible)
    {
        visible[slot] = cluster;
        status[candidate] = drawn_status;
    }
    else
    {
        status[candidate] = STATUS_OVERFLOW;
    }
}

[shader("compute")]
[numthreads(64, 1, 1)]
void cull_main(uint3 id : SV_DispatchThreadID)
{
    uint i = id.x;
    if (i >= cu.candidate_count)
        return;
    uint cluster = candidates[i];
    if (cu.mode == 0u)
    {
        append_visible(cluster, i, STATUS_DRAWN_MAIN);
        return;
    }
    ClusterHeader h = clusters[cluster];
    float3 c = cluster_center(h);
    float r = h.radius * RADIUS_SCALE;
    if (!in_frustum(cu.view_proj, c, r))
    {
        status[i] = STATUS_FRUSTUM;
        return;
    }
    if (cu.mode == 2u && cu.hzb_valid != 0u && hidden(cu.prev_view_proj, c, r))
    {
        uint slot;
        InterlockedAdd(counters[0], 1u, slot);
        occluded[slot] = i;
        if ((slot & 63u) == 0u)
            InterlockedAdd(post_args[0], 1u);
        status[i] = STATUS_OCCLUDED; // until cull_post says otherwise
        return;
    }
    append_visible(cluster, i, STATUS_DRAWN_MAIN);
}

[shader("compute")]
[numthreads(64, 1, 1)]
void cull_post(uint3 id : SV_DispatchThreadID)
{
    if (id.x >= counters[0])
        return;
    uint i = occluded[id.x];
    uint cluster = candidates[i];
    ClusterHeader h = clusters[cluster];
    float3 c = cluster_center(h);
    if (!hidden(cu.view_proj, c, h.radius * RADIUS_SCALE))
        append_visible(cluster, i, STATUS_DRAWN_POST);
}

// One 64 x 64 pixel tile per group of 256 threads; each thread reduces a 4 x 4 block
// (levels 1 and 2), then groupshared memory reduces levels 3 to 6.
groupshared uint lds[256];

[shader("compute")]
[numthreads(256, 1, 1)]
void hzb_build(uint3 gid : SV_GroupID, uint li : SV_GroupIndex)
{
    uint2 t = uint2(li & 15u, li >> 4u);
    uint2 base = gid.xy * 64u + t * 4u;
    uint w1 = level_width(1u);
    uint h1 = level_height(1u);
    uint m2 = 0xffffffffu;
    for (uint by = 0u; by < 2u; by++)
    {
        for (uint bx = 0u; bx < 2u; bx++)
        {
            uint m = 0xffffffffu;
            for (uint y = 0u; y < 2u; y++)
            {
                for (uint x = 0u; x < 2u; x++)
                {
                    uint2 p = base + uint2(bx * 2u + x, by * 2u + y);
                    if (p.x < cu.size.x && p.y < cu.size.y)
                        m = min(m, vis[p.y * cu.size.x + p.x].y);
                }
            }
            uint2 q = (base >> 1u) + uint2(bx, by);
            if (q.x < w1 && q.y < h1)
                hzb_out[q.y * w1 + q.x] = m;
            m2 = min(m2, m);
        }
    }
    {
        uint2 q = base >> 2u;
        if (q.x < level_width(2u) && q.y < level_height(2u))
            hzb_out[level_offset(2u) + q.y * level_width(2u) + q.x] = m2;
    }
    lds[li] = m2;
    GroupMemoryBarrierWithGroupSync();
    for (uint lv = 3u; lv <= HZB_LEVELS; lv++)
    {
        uint n = 16u >> (lv - 2u); // texels per side of this level within the tile
        uint m = 0xffffffffu;
        if (t.x < n && t.y < n)
        {
            uint s = (t.y * 2u) * 16u + t.x * 2u;
            m = min(min(lds[s], lds[s + 1u]), min(lds[s + 16u], lds[s + 17u]));
            uint2 q = gid.xy * n + t;
            if (q.x < level_width(lv) && q.y < level_height(lv))
                hzb_out[level_offset(lv) + q.y * level_width(lv) + q.x] = m;
        }
        GroupMemoryBarrierWithGroupSync();
        if (t.x < n && t.y < n)
            lds[t.y * 16u + t.x] = m;
        GroupMemoryBarrierWithGroupSync();
    }
}
