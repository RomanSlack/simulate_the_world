// Depth-pair test (core-coords-0005): draws surfaces through the blessed
// vertex path (core_coords.rte_clip) into a Depth32Float target with the
// engine's depth state (reversed-Z, infinite far, compare Greater) and writes
// each surface's id into an R32Uint colour target. The CPU counts pixels where
// the farther surface won.
import core_coords;

struct SurfaceVertex
{
    float3 local_pos; // anchor-local position, metres, anchor basis
    uint id;          // surface id written to the colour target
};

[[vk::binding(0, 0)]] ConstantBuffer<CameraGpu> camera;
[[vk::binding(1, 0)]] StructuredBuffer<AnchorRte> anchors;
[[vk::binding(2, 0)]] StructuredBuffer<SurfaceVertex> verts;

struct VsOut
{
    float4 pos : SV_Position;
    nointerpolation uint id : TEXCOORD0;
};

[shader("vertex")]
VsOut vs_main(uint vid : SV_VulkanVertexID)
{
    SurfaceVertex v = verts[vid];
    VsOut o;
    o.pos = rte_clip(camera, anchors[0], v.local_pos);
    o.id = v.id;
    return o;
}

[shader("fragment")]
uint fs_main(VsOut i) : SV_Target
{
    return i.id;
}
