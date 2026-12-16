// CPU vs GPU check of river_at / river_coverage (water-rivers-0004, src/bin/rivers-probe.rs).
// Two float4 per point: (xyz position relative to the camera, minor axis), (major axis
// direction in the river plane, major axis, 0); isotropic when major = minor (0009).
#include "river_surface.slang"

[[vk::binding(0, 0)]] StructuredBuffer<float4> probe_points;
[[vk::binding(1, 0)]] RWStructuredBuffer<float4> probe_out;  // coverage (river_at_fp), river_coverage_fp, depth_m, surface_h

[shader("compute")]
[numthreads(64, 1, 1)]
void probe(uint3 id : SV_DispatchThreadID)
{
    uint n, stride;
    probe_points.GetDimensions(n, stride);
    if (id.x >= n / 2)
        return;
    float4 q = probe_points[2 * id.x];
    float4 r = probe_points[2 * id.x + 1];
    RiverFootprint fp;
    fp.dir = r.xy;
    fp.major = r.z;
    fp.minor = q.w;
    RiverSample s = river_at_fp(q.xyz, fp);
    probe_out[id.x] = float4(s.coverage, river_coverage_fp(q.xyz, fp), s.depth_m, s.surface_h);
}
