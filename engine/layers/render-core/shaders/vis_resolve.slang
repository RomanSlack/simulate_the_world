// render.vis_resolve: full-screen pass that turns vis.buffer into vis.depth (Depth32Float,
// reversed Z) and vis.material_id (R16Uint, 0xffff where nothing was drawn).

#include "common.slang"

[[vk::binding(0, 0)]] ConstantBuffer<FrameUniforms> frame;
[[vk::binding(1, 0)]] StructuredBuffer<ClusterHeader> clusters;
[[vk::binding(2, 0)]] StructuredBuffer<uint2> vis; // x = low word (ids), y = high word (depth bits)

struct VsOut
{
    float4 pos : SV_Position;
};

[shader("vertex")]
VsOut vs_main(uint vid : SV_VulkanVertexID)
{
    VsOut o;
    float2 uv = float2(float((vid << 1) & 2), float(vid & 2));
    o.pos = float4(uv * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

struct FsOut
{
    uint material : SV_Target0;
    float depth : SV_Depth;
};

[shader("fragment")]
FsOut fs_main(VsOut i)
{
    uint2 px = uint2(i.pos.xy);
    uint2 v = vis[px.y * frame.size.x + px.x];
    FsOut o;
    if (v.y == 0u)
    {
        o.material = 0xffffu;
        o.depth = 0.0;
        return o;
    }
    uint cluster = v.x >> 7;
    o.material = clusters[cluster].material_layer & 0xffffu;
    o.depth = asfloat(v.y);
    return o;
}
