// Test kernel: calls the published atmosphere functions exactly as another layer would,
// with the atmosphere resources in descriptor set 1 (built by
// stw_atmosphere::sky_pass::consumer_bind_group) and its own I/O in set 0.

#define ATMOSPHERE_SET 1
#include "atmosphere_frame.slang"

// Two float4 per query. First: xyz = position (m, camera-relative) or direction, w = mode:
// 0 sun_radiance(pos), 1 sky_irradiance(n), 2 sky_radiance(dir),
// 3 / 4 apply_aerial_perspective(pos) transmittance / in-scatter. Second: xy = screen uv.
[[vk::binding(0, 0)]] StructuredBuffer<float4> queries;
[[vk::binding(1, 0)]] RWStructuredBuffer<float4> results;

[shader("compute")]
[numthreads(64, 1, 1)]
void consumer_probe_main(uint3 id : SV_DispatchThreadID)
{
    uint n, stride;
    queries.GetDimensions(n, stride);
    if (id.x >= n / 2)
        return;
    float4 q = queries[2 * id.x];
    float2 uv = queries[2 * id.x + 1].xy;
    float3 v;
    uint mode = uint(q.w);
    if (mode == 0)
        v = sun_radiance(q.xyz);
    else if (mode == 1)
        v = sky_irradiance(normalize(q.xyz));
    else if (mode == 2)
        v = sky_radiance(normalize(q.xyz));
    else
    {
        float3 t, l;
        apply_aerial_perspective(float3(0.0, 0.0, 0.0), uv, q.xyz, t, l);
        v = mode == 3 ? t : l;
    }
    results[id.x] = float4(v, 1.0);
}
