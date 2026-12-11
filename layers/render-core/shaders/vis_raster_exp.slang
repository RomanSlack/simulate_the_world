// Experiment only (render-core-0005, rc-bench rasterexp): indexed variants of the
// visibility raster and a no-atomic diagnostic. Kept apart from vis_raster.slang because
// SV_PrimitiveID needs wgpu PRIMITIVE_INDEX, which the reference profile does not require.
// Findings: experiments.jsonl (not adopted: p99 regression of the general form).

#include "common.slang"

[[vk::binding(0, 0)]] ConstantBuffer<FrameUniforms> frame;
[[vk::binding(1, 0)]] StructuredBuffer<float4> anchors;
[[vk::binding(2, 0)]] StructuredBuffer<ClusterHeader> clusters;
[[vk::binding(3, 0)]] StructuredBuffer<float4> vertices;
[[vk::binding(4, 0)]] StructuredBuffer<uint> triangles;
[[vk::binding(5, 0)]] RWStructuredBuffer<uint64_t> vis;

struct VsOut
{
    float4 pos : SV_Position;
    nointerpolation uint id : VIS_ID;
};

// The index buffer holds local vertex indices; the triangle index comes from
// SV_PrimitiveID (needs wgpu PRIMITIVE_INDEX), the cluster from a flat varying.

struct VsOutC
{
    float4 pos : SV_Position;
    nointerpolation uint cluster : VIS_CLUSTER;
};

// One instanced indexed draw, all clusters share the index list (heightfield topology).
[shader("vertex")]
VsOutC vs_indexed_inst(uint vid : SV_VulkanVertexID, uint cluster : SV_VulkanInstanceID)
{
    VsOutC o;
    ClusterHeader h = clusters[cluster];
    o.cluster = cluster;
    float3 p = vertices[h.vertex_offset + vid].xyz + anchors[h.anchor_slot].xyz;
    o.pos = mul(frame.view_proj, float4(p, 1.0));
    return o;
}

// One indexed draw per cluster (multi-draw indirect): base_vertex = vertex_offset,
// first_instance = cluster.
[shader("vertex")]
VsOutC vs_indexed_mdi(uint vid : SV_VulkanVertexID, uint cluster : SV_VulkanInstanceID)
{
    VsOutC o;
    o.cluster = cluster;
    float3 p = vertices[vid].xyz + anchors[clusters[cluster].anchor_slot].xyz;
    o.pos = mul(frame.view_proj, float4(p, 1.0));
    return o;
}

[shader("fragment")]
[earlydepthstencil]
void fs_prim(VsOutC i, uint prim : SV_PrimitiveID)
{
    uint2 px = uint2(i.pos.xy);
    uint64_t v = (uint64_t(asuint(i.pos.z)) << 32) | uint64_t((i.cluster << 7) | prim);
    InterlockedMax(vis[px.y * frame.size.x + px.x], v);
}

// Diagnostic: depth only, no atomic (how much of the pass is the fragment atomic).
[shader("fragment")]
[earlydepthstencil]
void fs_noatomic(VsOut i)
{
}
