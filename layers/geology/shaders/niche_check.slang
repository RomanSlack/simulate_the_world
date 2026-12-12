// Test kernel for qz_niche (tests/niche_gpu.rs): evaluates the GPU version at given
// camera-relative points and normals, for comparison with the f64 twin. Shows the include
// order a consumer uses (rock_niche_frame.slang).

#include "procgen.slang"
#include "rock_niche_frame.slang"

[[vk::binding(0, 0)]] ConstantBuffer<NicheFrame> NF;
[[vk::binding(1, 0)]] StructuredBuffer<float4> pts;   // xyz camera-relative point (m)
[[vk::binding(2, 0)]] StructuredBuffer<float4> nrm;   // xyz surface normal (ECEF)
[[vk::binding(3, 0)]] RWStructuredBuffer<float4> res; // (niche, mean, ratio, 0)

OctaveSeed3 qz_seed(uint slot)
{
    return qz_niche_seed(NF, slot);
}

#include "rock_niche.slang"

[shader("compute")]
[numthreads(64, 1, 1)]
void niche_check_main(uint3 id : SV_DispatchThreadID)
{
    uint n, stride;
    pts.GetDimensions(n, stride);
    if (id.x >= n)
        return;
    res[id.x] = float4(qz_niche(NF, pts[id.x].xyz, nrm[id.x].xyz), 0.0);
}
