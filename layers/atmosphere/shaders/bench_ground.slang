// Bench and gallery stand-in for the scene (never used by the engine): the fitted
// sphere's ground as one full-screen pass writing vis.depth (reversed Z) and color.hdr
// (Lambertian, lit by sun_radiance and sky_irradiance through the consumer set, which
// also exercises those functions in a raster pipeline). The atmosphere is set 1.

#define ATMOSPHERE_SET 1
#include "atmosphere_frame.slang"

struct GroundFrame
{
    float4x4 view_proj; // camera-relative, metres, reversed-Z infinite
    float4 albedo;      // rgb
};

[[vk::binding(0, 0)]] ConstantBuffer<GroundFrame> ground;

struct VsOut
{
    float4 pos : SV_Position;
};

[shader("vertex")]
VsOut ground_vs(uint vid : SV_VulkanVertexID)
{
    float2 p = float2(float((vid << 1) & 2u), float(vid & 2u));
    VsOut o;
    o.pos = float4(p * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

struct FsOut
{
    float4 color : SV_Target0;
    float depth : SV_Depth;
};

[shader("fragment")]
FsOut ground_fs(VsOut i)
{
    float2 ndc = float2((i.pos.x / float(atmo_frame.size.x)) * 2.0 - 1.0, 1.0 - (i.pos.y / float(atmo_frame.size.y)) * 2.0);
    float4 wp = mul(atmo_frame.inv_view_proj, float4(ndc, 1.0, 1.0));
    float3 dir = normalize(wp.xyz / wp.w);
    float b = atmo.radii.x;
    float hc = atmo_frame.cam.x;
    float rc = b + hc;
    float mu = dot(dir, atmo_frame.up.xyz);
    float disc = rc * rc * mu * mu - hc * (2.0 * b + hc);
    if (mu >= 0.0 || disc < 0.0)
        discard;
    float t = max(-rc * mu - sqrt(disc), 0.0); // km
    float3 p = dir * (t * 1e3);
    float4 clip = mul(ground.view_proj, float4(p, 1.0));
    float3 n = normalize(atmo_frame.up.xyz * rc + dir * t);
    float3 e = sun_radiance(p) * max(dot(n, atmo_frame.sun.xyz), 0.0) + sky_irradiance(n);
    FsOut o;
    o.color = float4(ground.albedo.rgb * e / PI * atmo_frame.solar.w, 1.0);
    o.depth = clip.z / clip.w;
    return o;
}
