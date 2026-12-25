// Pass `atmosphere.air_shadow` (ADR 0305): the light missing from the haze where clouds or
// mountains keep the sun off the air. Mirrors src/air_shadow.rs (`deficit`, `terrain_visibility`).
//
// AIR_SIZE columns over the screen x AIR_SLICES slices, which are the first slices of the
// aerial-perspective froxels. The step from one froxel slice to the next already is the
// sunlight scattered in between, so nothing of the atmosphere is integrated again: a slice
// costs one froxel read, and AIR_SUB reads of each shadow map. Samples sit at fixed
// distances from the camera without jitter: no noise, and both maps are smooth over the
// 0.1 to 0.2 km of their texels.
//
// Output, two blocks of slices as in `atmosphere.ap_inscatter`: missing light of air (phase
// applied), then of aerosol without its phase, x TOA irradiance x lut_scale.

#include "atmosphere_frame.slang"

struct AirShadowFrame
{
    float4 cloud_u;  // cloud map: u = dot(p, xyz) + w, p camera-relative (m)
    float4 cloud_v;
    float4 cloud;    // x: 1 = on; y, z: base and top of the clouds (m above the atmosphere's ground)
    float4 shade_u;  // terrain shade map, as the cloud map
    float4 shade_v;
    float4 shade;    // x: strength (0 = off); y: map height 0 (m above the atmosphere's ground); z: smallest half width of the edge (m)
    float4 deck;     // rgb: light of a closed deck scattered per sunlight scattered (1/sr), w: how closed it is (0 to 1)
};

[[vk::binding(18, 0)]] ConstantBuffer<AirShadowFrame> asf;
[[vk::binding(19, 0)]] Texture2D<float> cloud_map;     // clouds.sun_transmittance (ADR 0037)
[[vk::binding(20, 0)]] Texture2D<float2> shade_map;    // x: shadow top (m), y: distance to what casts it (km)
[[vk::binding(21, 0)]] [[vk::image_format("rgba16f")]] WTexture3D<float4> air_out;

static const uint AIR_SUB = 4u;
static const float SUN_RADIUS = 0.00465;

float cloud_visibility(float3 p, float z)
{
    if (asf.cloud.x <= 0.0)
        return 1.0;
    float2 uv = float2(dot(p, asf.cloud_u.xyz) + asf.cloud_u.w, dot(p, asf.cloud_v.xyz) + asf.cloud_v.w);
    // The map holds the whole cloud layer: right below it, fading out through it.
    return lerp(cloud_map.SampleLevel(atmo_sampler, uv, 0.0), 1.0, smoothstep(asf.cloud.y, asf.cloud.z, z));
}

float terrain_visibility(float3 p, float z)
{
    if (asf.shade.x <= 0.0)
        return 1.0;
    float2 uv = float2(dot(p, asf.shade_u.xyz) + asf.shade_u.w, dot(p, asf.shade_v.xyz) + asf.shade_v.w);
    float2 s = shade_map.SampleLevel(atmo_sampler, uv, 0.0);
    float w = s.y * 1000.0 * SUN_RADIUS + asf.shade.z;
    float v = saturate(0.5 + 0.5 * (z - asf.shade.y - s.x) / w);
    // Nothing is known outside the map: fade out over its last tenth.
    float2 d = min(uv, 1.0 - uv);
    return lerp(1.0, v, asf.shade.x * saturate(min(d.x, d.y) * 10.0));
}

[shader("compute")]
[numthreads(8, 8, 1)]
void air_shadow_main(uint3 id : SV_DispatchThreadID)
{
    uint w, hh, dd;
    air_out.GetDimensions(w, hh, dd);
    if (id.x >= w || id.y >= hh)
        return;
    float2 uv = (float2(id.xy) + 0.5) / float2(w, hh);
    float4 wp = mul(atmo_frame.inv_view_proj, float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 1.0, 1.0));
    float3 dir = normalize(wp.xyz / wp.w);
    float ph_r = rayleigh_phase(dot(dir, atmo_frame.sun.xyz));
    float h = atmo_frame.cam.x;
    float r_mu = (atmo.radii.x + h) * dot(dir, atmo_frame.up.xyz);
    float3 ray = float3(0.0, 0.0, 0.0);
    float3 mie = float3(0.0, 0.0, 0.0);
    float3 m_prev = float3(0.0, 0.0, 0.0);
    float3 l_prev = float3(0.0, 0.0, 0.0);
    float t_prev = 0.0;
    for (uint k = 0; k < uint(AIR_SLICES); k++)
    {
        float f = (float(k) + 1.0) / AP_SLICES;
        float t = AP_RANGE_KM * f * f;
        float vis = 0.0;
        float open = 0.0;
        for (uint s = 0; s < AIR_SUB; s++)
        {
            float ts = lerp(t_prev, t, (float(s) + 0.5) / float(AIR_SUB));
            float z = height_from_rho2(atmo, rho2_along(atmo, h, r_mu, ts)) * 1000.0;
            float3 p = dir * (ts * 1000.0);
            float c = cloud_visibility(p, z);
            open += c;
            vis += c * terrain_visibility(p, z);
        }
        float shade = 1.0 - vis / float(AIR_SUB);
        float3 m = atmo_ap_inscatter.SampleLevel(atmo_sampler, float3(uv, (AP_SLICES + float(k) + 0.5) / (2.0 * AP_SLICES)), 0.0).rgb;
        float3 full = max(m - m_prev, float3(0.0, 0.0, 0.0));
        float3 dm = full * shade;
        m_prev = m;
        // Air scatters the same light in the ratio of the two scattering coefficients.
        Medium med = sample_medium(atmo, height_from_rho2(atmo, rho2_along(atmo, h, r_mu, 0.5 * (t_prev + t))));
        t_prev = t;
        mie += dm;
        float3 ratio = med.sca_ray / max(med.sca_mie, float3(1e-9, 1e-9, 1e-9));
        ray += dm * ratio * ph_r;
        // Under a closed deck the rest is not lit by a clear blue sky either: take that light
        // out too (what the first block holds besides the sunlight scattered by air) and put
        // the diffuse light of the deck and the ground in.
        float w_deck = asf.deck.w * (1.0 - open / float(AIR_SUB));
        if (asf.deck.w > 0.0)
        {
            float3 l = atmo_ap_inscatter.SampleLevel(atmo_sampler, float3(uv, (float(k) + 0.5) / (2.0 * AP_SLICES)), 0.0).rgb;
            ray += w_deck * (max(l - l_prev - full * ratio * ph_r, float3(0.0, 0.0, 0.0)) - full * (1.0 + ratio) * asf.deck.rgb);
            l_prev = l;
        }
        air_out.Store(uint3(id.xy, k), float4(ray, 1.0));
        air_out.Store(uint3(id.xy, k + uint(AIR_SLICES)), float4(mie, 1.0));
    }
}
