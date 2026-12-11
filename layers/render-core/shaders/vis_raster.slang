// render.vis_raster_hw: hardware raster path into the 64-bit visibility buffer.
//
// One instanced, non-indexed draw: instance = cluster, vertex = 3 * triangle + corner.
// Vertices are pulled from storage buffers (no vertex buffers). The fragment
// shader writes nothing to render targets; it does
//   atomicMax(vis[pixel], (depth_bits << 32) | (cluster << 7) | triangle)
// Reversed Z, so larger depth is closer and max keeps the nearest surface.
// Depth is SV_Position.z (window-space, 0 = infinitely far).

#include "common.slang"

[[vk::binding(0, 0)]] ConstantBuffer<FrameUniforms> frame;
[[vk::binding(1, 0)]] StructuredBuffer<float4> anchors;
[[vk::binding(2, 0)]] StructuredBuffer<ClusterHeader> clusters;
[[vk::binding(3, 0)]] StructuredBuffer<float4> vertices;
[[vk::binding(4, 0)]] StructuredBuffer<uint> triangles; // 3 x 8-bit local indices per triangle
[[vk::binding(5, 0)]] RWStructuredBuffer<uint64_t> vis;

struct VsOut
{
    float4 pos : SV_Position;
    nointerpolation uint id : VIS_ID;
};

[shader("vertex")]
VsOut vs_main(uint vid : SV_VulkanVertexID, uint cluster : SV_VulkanInstanceID)
{
    VsOut o;
    ClusterHeader h = clusters[cluster];
    uint tri = vid / 3;
    o.id = (cluster << 7) | tri;
    if (tri >= h.triangle_count)
    {
        // Clusters with fewer than 128 triangles: emit a degenerate triangle.
        o.pos = float4(0.0, 0.0, 0.0, 0.0);
        return o;
    }
    uint packed = triangles[h.index_offset + tri];
    uint local = (packed >> (8 * (vid % 3))) & 0xffu;
    float3 p = vertices[h.vertex_offset + local].xyz + anchors[h.anchor_slot].xyz;
    o.pos = mul(frame.view_proj, float4(p, 1.0));
    return o;
}

void write_vis(VsOut i)
{
    uint2 px = uint2(i.pos.xy);
    uint64_t v = (uint64_t(asuint(i.pos.z)) << 32) | uint64_t(i.id);
    InterlockedMax(vis[px.y * frame.size.x + px.x], v);
}

// Visibility decided by the atomic alone (no depth test).
[shader("fragment")]
void fs_main(VsOut i)
{
    write_vis(i);
}

// Same, but with the depth test (GreaterEqual, depth write) forced before the shader
// runs, so occluded fragments skip the atomic. GreaterEqual keeps equal-depth
// fragments, so the id tie-break stays the atomicMax rule.
[shader("fragment")]
[earlydepthstencil]
void fs_main_early(VsOut i)
{
    write_vis(i);
}
