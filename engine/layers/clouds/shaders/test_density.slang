// Parity kernel for clouds-0005: cloud_density at a list of points.
// points (binding 4): 4 floats per point (offset xyz from the anchor in metres, footprint m).
// out (binding 5): 2 floats per point (sigma_t per m, ice fraction).
#include "clouds.slang"

[[vk::binding(4, 0)]] StructuredBuffer<float> points;
[[vk::binding(5, 0)]] RWStructuredBuffer<float> density_out;

[shader("compute")]
[numthreads(64, 1, 1)]
void density_main(uint3 tid: SV_DispatchThreadID)
{
    uint nout, stride;
    density_out.GetDimensions(nout, stride);
    uint i = tid.x;
    if (i * 2u + 1u >= nout) return;
    float3 o = float3(points[4u * i], points[4u * i + 1u], points[4u * i + 2u]);
    CloudSample s = cloud_density(o, points[4u * i + 3u]);
    density_out[2u * i] = s.sigma_t;
    density_out[2u * i + 1u] = s.ice_fraction;
}
