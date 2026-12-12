// CPU vs GPU check of river_at / river_coverage (water-rivers-0004, src/bin/rivers-probe.rs).
#include "river_surface.slang"

[[vk::binding(0, 0)]] StructuredBuffer<float4> probe_points; // xyz: position relative to the camera (m); w: footprint (m)
[[vk::binding(1, 0)]] RWStructuredBuffer<float4> probe_out;  // coverage (river_at), river_coverage, depth_m, surface_h

[shader("compute")]
[numthreads(64, 1, 1)]
void probe(uint3 id : SV_DispatchThreadID)
{
    uint n, stride;
    probe_points.GetDimensions(n, stride);
    if (id.x >= n)
        return;
    float4 q = probe_points[id.x];
    RiverSample s = river_at(q.xyz, q.w);
    probe_out[id.x] = float4(s.coverage, river_coverage(q.xyz, q.w), s.depth_m, s.surface_h);
}
