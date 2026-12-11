// lighting.sun_cascades: the two cached sun cascades (lighting-gi-0004; spec Decision 1,
// mid segment). Rust side and the cache rules: src/sun.rs.
//
// Casters are render-core's cluster pools (same format and anchors as the visibility
// buffer) restricted to `cull.candidates`, the selection's unculled list for this frame.
// Each frame redraws only *regions*: rectangles of a cascade's window that scrolled in
// or a slice of a time-sliced full redraw. Cascade texels are addressed toroidally: a
// window texel (u, v) lives at physical texel ((u + phase) mod N, (v + phase) mod N), so
// a region is drawn as up to four pieces with a scissor and a shift each.
//
// - cs_cull: one thread per candidate cluster; tests its bounding sphere against every
//   region and appends it to the region's instance list (integer atomics). List order
//   varies run to run, but the depth result is the minimum over fragments, so the
//   cascade texels do not depend on it.
// - vs_clear: full-target triangle at depth 1 (far), drawn with compare Always under
//   the piece's scissor, so a region starts empty.
// - vs_caster: depth-only, two-sided; instance i draws cluster list[region][i].
//
// Depth is a world-anchored orthographic depth: 0 nearest the sun.

#include "common.slang"

static const uint MAX_REGIONS = 8u;

struct Region
{
    float4 lx;   // xyz: light x axis / texel (camera-relative frame), w: window offset
    float4 ly;   // same for y
    float4 lz;   // xyz: -sun / (2 Zr), w: depth offset. depth = dot(p, lz.xyz) + lz.w
    int4 rect;   // window texels: x0, y0, x1, y1 (exclusive ends)
    uint4 slice; // x: S, y: i: only clusters with id = i (mod S); S <= 1 draws all
};

struct CullUniform
{
    Region regions[MAX_REGIONS];
    uint4 counts;       // x: candidates, y: regions, z: list capacity per region, w: 0
    uint4 excluded;     // xy: bitmask of layer ids 0..63 never drawn into a cascade
};

struct Piece
{
    float4 shift;       // xy: physical = window + shift; z: 1 / N; w: 0
    uint4 region;       // x: region index
};

[[vk::binding(0, 0)]] ConstantBuffer<CullUniform> cu;
[[vk::binding(1, 0)]] StructuredBuffer<float4> anchors;
[[vk::binding(2, 0)]] StructuredBuffer<ClusterHeader> clusters;
[[vk::binding(3, 0)]] StructuredBuffer<float4> vertices;
[[vk::binding(4, 0)]] StructuredBuffer<uint> triangles;
[[vk::binding(5, 0)]] StructuredBuffer<uint> candidates;
[[vk::binding(6, 0)]] RWStructuredBuffer<uint> lists;   // region r: [r * capacity, (r + 1) * capacity)
[[vk::binding(7, 0)]] RWStructuredBuffer<uint> args;    // region r: [384, count, 0, 0] at 4 r
// The same list buffer, read-only, for the vertex stage (no writable storage there).
[[vk::binding(8, 0)]] StructuredBuffer<uint> lists_ro;
[[vk::binding(0, 1)]] ConstantBuffer<Piece> piece;

[shader("compute")]
[numthreads(64, 1, 1)]
void cs_cull(uint3 tid : SV_DispatchThreadID)
{
    uint i = tid.x;
    if (i >= cu.counts.x)
        return;
    uint c = candidates[i];
    ClusterHeader h = clusters[c];
    uint layer = h.material_layer >> 16u;
    if (layer < 64u)
    {
        uint word = (layer < 32u) ? cu.excluded.x : cu.excluded.y;
        if (((word >> (layer & 31u)) & 1u) != 0u)
            return;
    }
    float3 p = anchors[h.anchor_slot].xyz + float3(h.center_x, h.center_y, h.center_z);
    for (uint r = 0u; r < cu.counts.y; r++)
    {
        Region g = cu.regions[r];
        float u = dot(p, g.lx.xyz) + g.lx.w;
        float v = dot(p, g.ly.xyz) + g.ly.w;
        float ru = h.radius * length(g.lx.xyz) + 1.0;
        float rv = h.radius * length(g.ly.xyz) + 1.0;
        // No `continue` here: loops with continue miscompiled to a GPU hang in
        // sun_vis.slang on this toolchain (lighting-gi-0004 log).
        bool inside = u + ru >= float(g.rect.x) && u - ru <= float(g.rect.z) && v + rv >= float(g.rect.y) && v - rv <= float(g.rect.w);
        // Caster slices of a time-sliced redraw: by cluster id, which is stable across
        // frames (a candidate index is not).
        inside = inside && (g.slice.x <= 1u || (c % g.slice.x) == g.slice.y);
        if (inside)
        {
            uint slot;
            InterlockedAdd(args[4u * r + 1u], 1u, slot);
            if (slot < cu.counts.z)
                lists[r * cu.counts.z + slot] = c;
        }
    }
}

struct VsOut
{
    float4 pos : SV_Position;
};

[shader("vertex")]
VsOut vs_clear(uint vid : SV_VulkanVertexID)
{
    VsOut o;
    float2 uv = float2(float((vid << 1) & 2), float(vid & 2));
    o.pos = float4(uv * 2.0 - 1.0, 1.0, 1.0);
    return o;
}

[shader("vertex")]
VsOut vs_caster(uint vid : SV_VulkanVertexID, uint instance : SV_VulkanInstanceID)
{
    VsOut o;
    uint r = piece.region.x;
    uint cap = cu.counts.z;
    if (instance >= cap)
    {
        o.pos = float4(0.0, 0.0, 0.0, 0.0);
        return o;
    }
    uint cluster = lists_ro[r * cap + instance];
    ClusterHeader h = clusters[cluster];
    uint tri = vid / 3u;
    if (tri >= h.triangle_count)
    {
        o.pos = float4(0.0, 0.0, 0.0, 0.0);
        return o;
    }
    uint packed = triangles[h.index_offset + tri];
    uint local = (packed >> (8u * (vid % 3u))) & 0xffu;
    float3 p = vertices[h.vertex_offset + local].xyz + anchors[h.anchor_slot].xyz;
    Region g = cu.regions[r];
    float u = dot(p, g.lx.xyz) + g.lx.w + piece.shift.x;
    float v = dot(p, g.ly.xyz) + g.ly.w + piece.shift.y;
    float z = dot(p, g.lz.xyz) + g.lz.w;
    // Physical texel (u, v) -> NDC; texture row 0 is NDC y = +1.
    o.pos = float4(u * piece.shift.z * 2.0 - 1.0, 1.0 - v * piece.shift.z * 2.0, z, 1.0);
    return o;
}
