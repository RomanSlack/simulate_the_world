// Test kernel of cloud_inner_light.slang (tests/inner_light.rs).
// in (binding 0): e_up, e_dn, hn, sigma per case; out (binding 1): ambient, scatter share.
#include "cloud_inner_light.slang"

[[vk::binding(0, 0)]] StructuredBuffer<float> il_in;
[[vk::binding(1, 0)]] RWStructuredBuffer<float> il_out;

[shader("compute")]
[numthreads(64, 1, 1)]
void inner_light_main(uint3 tid: SV_DispatchThreadID)
{
    uint nout, stride;
    il_out.GetDimensions(nout, stride);
    uint i = tid.x;
    if (i * 2u + 1u >= nout) return;
    float3 a = cl_inner_ambient(float3(il_in[4u * i]), float3(il_in[4u * i + 1u]), il_in[4u * i + 2u]);
    il_out[2u * i] = a.x;
    il_out[2u * i + 1u] = cl_scatter_again(il_in[4u * i + 3u]);
}
