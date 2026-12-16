// Baked-vs-direct probe (clouds-0010, `clouds_bench parity --baked`): the density the march
// sees at a list of points (clipmap where a valid level holds the point, else direct), and the
// level used. points (binding 20): offset xyz from the camera (m), footprint (m).
// out (binding 21): 2 floats per point (sigma_t per m, level + blend weight, -1 = direct).
#include "cloud_field.slang"
#include "clipmap.slang"

[[vk::binding(20, 0)]] StructuredBuffer<float> fp_points;
[[vk::binding(21, 0)]] RWStructuredBuffer<float> fp_out;

[shader("compute")]
[numthreads(64, 1, 1)]
void clip_probe_main(uint3 tid: SV_DispatchThreadID)
{
    uint nout, stride;
    fp_out.GetDimensions(nout, stride);
    uint i = tid.x;
    if (i * 2u + 1u >= nout) return;
    float3 o = float3(fp_points[4u * i], fp_points[4u * i + 1u], fp_points[4u * i + 2u]);
    float fp = fp_points[4u * i + 3u];
    bool ok;
    float lod;
    float s = clip_sigma_lod(o, cl_height(o), fp, ok, lod);
    if (!ok)
    {
        s = cloud_density(o, fp).sigma_t;
        lod = -1.0;
    }
    fp_out[2u * i] = s;
    fp_out[2u * i + 1u] = lod;
}
