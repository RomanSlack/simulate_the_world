// render.vis_raster_hw: hardware raster path into the 64-bit visibility buffer.
//
// One instanced, non-indexed draw: instance = cluster, vertex = 3 * triangle + corner.
// Vertices are pulled from storage buffers (no vertex buffers). The fragment shader
// writes no render target; it does
//   atomicMax(vis[pixel], (depth_bits << 32) | (cluster << 7) | triangle)
// Reversed Z, so larger depth is closer and max keeps the nearest surface.
// Depth is SV_Position.z (window-space, 0 = infinitely far).
//
// The depth test (GreaterEqual, depth write on vis.depth) is forced to run before the
// shader, so occluded fragments skip the atomic: 5x faster on the fixed-clusters scene
// (depth complexity 57), 4% on terrain (experiments.jsonl). GreaterEqual lets
// equal-depth fragments through, so the id tie-break is still the atomicMax rule and
// the result does not depend on draw order.

#include "common.slang"

[[vk::binding(0, 0)]] ConstantBuffer<FrameUniforms> frame;
[[vk::binding(1, 0)]] StructuredBuffer<float4> anchors;
[[vk::binding(2, 0)]] StructuredBuffer<ClusterHeader> clusters;
[[vk::binding(3, 0)]] StructuredBuffer<float4> vertices;
[[vk::binding(4, 0)]] StructuredBuffer<uint> triangles; // 3 x 8-bit local indices per triangle
[[vk::binding(5, 0)]] RWStructuredBuffer<uint64_t> vis;
// Culled path only (render-core-0005): visible cluster indices written by the cull pass.
[[vk::binding(6, 0)]] StructuredBuffer<uint> visible;

struct VsOut
{
    float4 pos : SV_Position;
    nointerpolation uint id : VIS_ID;
};

// All clusters: instance = cluster index.
[shader("vertex")]
VsOut vs_main(uint vid : SV_VulkanVertexID, uint cluster : SV_VulkanInstanceID)
{
    return raster_vertex(vid, cluster);
}

// Culled path: instance indexes the visible list. The id written to vis.buffer is still
// the cluster's pool index, so culled and unculled renders are comparable bit for bit.
[shader("vertex")]
VsOut vs_list(uint vid : SV_VulkanVertexID, uint instance : SV_VulkanInstanceID)
{
    return raster_vertex(vid, visible[instance]);
}

VsOut raster_vertex(uint vid, uint cluster)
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

[shader("fragment")]
[earlydepthstencil]
void fs_main(VsOut i)
{
    uint2 px = uint2(i.pos.xy);
    uint64_t v = (uint64_t(asuint(i.pos.z)) << 32) | uint64_t(i.id);
    InterlockedMax(vis[px.y * frame.size.x + px.x], v);
}
