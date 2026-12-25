// weather.map: what the air march needs to know about each column of the
// surrounding country. For every map texel: optical depth of the cloud above,
// the altitude of its base, the rain leaving it, and the altitude above which
// the ground no longer shades it from the sun.
#include "air_common.slang"
#define CLOUDS_SET 1
#include "cloud_field.slang"

[[vk::binding(0, 0)]] ConstantBuffer<AirFrame> af;
[[vk::binding(1, 0)]] Texture2D<float4> ground;
[[vk::binding(2, 0)]] SamplerState lin;
[[vk::binding(3, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> sky_map;

[shader("compute")]
[numthreads(8, 8, 1)]
void map_main(uint3 thread : SV_DispatchThreadID)
{
    // The pass draws a share of the rows per frame (air.rs `map_rows`).
    uint2 id = thread.xy + uint2(0, uint(af.band.z));
    uint n = uint(2.0 * af.grid.x / af.grid.z + 0.5);
    if (any(id >= n)) return;
    float2 q = ((float2(id) + 0.5) / float(n) * 2.0 - 1.0) * af.grid.x;
    float h0 = ground.SampleLevel(lin, q / (2.0 * af.grid.x) + 0.5, 0.0).x;

    // Highest line of sight to the sun over the terrain on the way there.
    float2 toward = float2(dot(af.sun.xyz, af.east.xyz), dot(af.sun.xyz, af.north.xyz));
    float flat_len = length(toward);
    float shade = -1000.0;
    if (flat_len > 0.02)
    {
        float slope = af.sun.w / flat_len;
        toward /= flat_len;
        float s = af.grid.y;
        for (uint i = 0u; i < 56u; i++)
        {
            float2 a = q + toward * s;
            float h = ground.SampleLevel(lin, a / (2.0 * af.grid.x) + 0.5, 0.0).x;
            float inside = max(abs(a.x), abs(a.y)) < af.grid.x ? 1.0 : 0.0;
            shade = max(shade, lerp(-1000.0, h - s * slope - s * s / (2.0 * AIR_R), inside));
            s = s * 1.055 + 0.55 * af.grid.y;
        }
    }

    // Camera-relative point on the ellipsoid under this texel, then the cloud
    // column over it.
    float2 d = q - float2(af.east.w, af.north.w);
    float drop = dot(d, d) / (2.0 * AIR_R);
    float3 foot = af.east.xyz * d.x + af.north.xyz * d.y - af.up.xyz * (drop + af.up.w);
    float3 zen = normalize(cl_pf3(0u) + foot);
    CloudCol c = cl_column(foot + zen * 3000.0);
    float tau = 0.0;
    float source = 0.0;
    float base = 3500.0;
    float weight = 0.0;
    for (uint l = 0u; l < 2u; l++)
    {
        ClLayer L = cl_col_layer(c, l);
        // The regional front already carries falling rain in its low layer.
        float on = (L.sigma_l > 0.0 && L.z1 > L.z0 && !(l == 0u && c.front > 0.5)) ? 1.0 : 0.0;
        float t = 0.0;
        for (uint k = 0u; k < 8u; k++)
        {
            float z = lerp(L.z0, L.z1, (float(k) + 0.5) / 8.0);
            float3 o = foot + zen * z;
            float ice;
            if (on > 0.0)
                t += cl_weather_sigma(c, l, cl_height(o), o, cl_dcov(o), 150.0, ice) * (L.z1 - L.z0) / 8.0;
        }
        tau += t;
        source += t * (c.front > 0.5 ? 0.0 : 1.0);
        float w = t + 0.001 * on;
        base = lerp(base, L.z0, w / max(weight + w, 1e-4));
        weight += w;
    }
    float rain = smoothstep(af.haze.w, 2.6 * af.haze.w, source);
    sky_map.Store(id, float4(min(tau, 1000.0), base, rain, max(shade, h0 - 200.0)));
}
