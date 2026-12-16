// render-core-0007 fault injection for the depth ladder (src/ladder.rs). Test only.

#include "common.slang"

[[vk::binding(0, 0)]] ConstantBuffer<FrameUniforms> frame;
[[vk::binding(5, 0)]] RWStructuredBuffer<uint64_t> vis;

struct VsOut
{
    float4 pos : SV_Position;
    nointerpolation uint id : VIS_ID;
};

// Store the depth a conventional
// float depth buffer would keep. Conventional z = 1 - near/w lies near 1.0, where f32
// spacing is 2^-24, so the reversed value near/w is rounded to a multiple of 2^-24
// (integer rounding, which no compiler can fold away). Used with depth compare Always.
[shader("fragment")]
void fs_conventional_depth(VsOut i)
{
    uint2 px = uint2(i.pos.xy);
    float q = float(uint(i.pos.z * 16777216.0 + 0.5)) * (1.0 / 16777216.0);
    uint64_t v = (uint64_t(asuint(q)) << 32) | uint64_t(i.id);
    InterlockedMax(vis[px.y * frame.size.x + px.x], v);
}
