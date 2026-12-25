// `app.blade_haze`: aerial perspective for what shows between grass blades.
//
// A pixel a blade only partly covers carries the blade's depth, so atmosphere.composite gives
// all of it the haze of the few metres to the blade. A stem in front of a mountain 14 km away
// then had an unhazed, nearly black fringe. Here the uncovered share gets the haze of what the
// nearest open pixel beside the blade shows, or the sky.

#define ATMOSPHERE_SET 0
#include "atmosphere_frame.slang"

[[vk::binding(0, 1)]] Texture2D<float> vis_depth;       // reversed Z
[[vk::binding(1, 1)]] Texture2D<float4> grass_surface;  // r: blade coverage
[[vk::binding(2, 1)]] Texture2D<float4> trees_surface;  // a >= 1: a tree is drawn here
#include "behind_blade.slang"

struct VsOut
{
    float4 pos : SV_Position;
};

[shader("vertex")]
VsOut haze_vs(uint vid : SV_VulkanVertexID)
{
    float2 p = float2(float((vid << 1) & 2u), float(vid & 2u));
    VsOut o;
    o.pos = float4(p * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

// Share of the pixel that shows the background, and where blade and background are (km;
// ground 0 = sky). 0 where the correction does not apply.
float gap(float2 pos, out float3 dir, out float blade_km, out float ground_km)
{
    int3 px = int3(int2(pos), 0);
    dir = float3(0.0, 0.0, 1.0);
    blade_km = 0.0;
    ground_km = 0.0;
    float cover = grass_surface.Load(px).r;
    float z = vis_depth.Load(px);
    if (cover <= 0.0 || cover >= .996 || z <= 0.0 || trees_surface.Load(px).a >= 1.0)
        return 0.0;
    int3 open = behind_blade(px.xy, int2(atmo_frame.size.xy), z);
    if (open.z == 0)
        return 0.0;
    float zg = vis_depth.Load(px + int3(open.xy, 0));
    float2 ndc = float2(pos.x / float(atmo_frame.size.x) * 2.0 - 1.0, 1.0 - pos.y / float(atmo_frame.size.y) * 2.0);
    float4 wp = mul(atmo_frame.inv_view_proj, float4(ndc, z, 1.0));
    float3 p = wp.xyz / wp.w;
    float d = length(p);
    dir = p / max(d, 1e-6);
    blade_km = d * 1e-3;
    ground_km = zg > 0.0 ? blade_km * max(z / zg, 1.0) : 0.0;
    return zg > 0.0 && ground_km - blade_km < .05 ? 0.0 : 1.0 - cover;
}

// Draw 1, blend dst x src. The composite has already multiplied by the blade's transmittance.
[shader("fragment")]
float4 haze_mul_fs(VsOut i) : SV_Target0
{
    float3 dir;
    float blade_km, ground_km;
    float open = gap(i.pos.xy, dir, blade_km, ground_km);
    if (open <= 0.0)
        discard;
    float3 behind = ground_km > 0.0 ? ap_transmittance_march(dir, blade_km, ground_km, uint(atmo_frame.cam.y)) : float3(0.0);
    return float4(lerp(float3(1.0), behind, open), 1.0);
}

// Draw 2, blend dst + src.
[shader("fragment")]
float4 haze_add_fs(VsOut i) : SV_Target0
{
    float3 dir;
    float blade_km, ground_km;
    float open = gap(i.pos.xy, dir, blade_km, ground_km);
    if (open <= 0.0)
        discard;
    float2 uv = i.pos.xy / float2(atmo_frame.size.xy);
    float3 behind = ground_km > 0.0 ? aerial_inscatter_scaled(uv, dir, ground_km) : sky_radiance_scaled(dir);
    return float4(open * max(behind - aerial_inscatter_scaled(uv, dir, blade_km), 0.0), 0.0);
}
