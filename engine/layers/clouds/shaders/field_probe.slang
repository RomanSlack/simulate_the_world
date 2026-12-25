// Parity kernel for the texture backend (clouds-0006, `clouds_bench parity`):
// cloud_density at a list of points, as tests/gpu_density.rs does for the buffer backend.
// points (binding 20): 4 floats per point (offset xyz from the anchor in metres, footprint m).
// out (binding 21): 2 floats per point (sigma_t per m, ice fraction); a negative footprint
// asks for (col_full_sigma, column optical depth at full cover) instead.
#include "cloud_field.slang"

[[vk::binding(20, 0)]] StructuredBuffer<float> fp_points;
[[vk::binding(21, 0)]] RWStructuredBuffer<float> fp_out;

[shader("compute")]
[numthreads(64, 1, 1)]
void field_probe_main(uint3 tid: SV_DispatchThreadID)
{
    uint nout, stride;
    fp_out.GetDimensions(nout, stride);
    uint i = tid.x;
    if (i * 2u + 1u >= nout) return;
    float3 o = float3(fp_points[4u * i], fp_points[4u * i + 1u], fp_points[4u * i + 2u]);
    float fp = fp_points[4u * i + 3u];
    if (fp < 0.0)
    {
        float tc;
        fp_out[2u * i] = col_full_sigma(cl_column(o), cl_height(o), -fp, tc);
        fp_out[2u * i + 1u] = tc;
        return;
    }
    CloudSample s = cloud_density(o, fp);
    fp_out[2u * i] = s.sigma_t;
    fp_out[2u * i + 1u] = s.ice_fraction;
}
