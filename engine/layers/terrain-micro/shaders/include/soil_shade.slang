// Shades the ground of soil.detail (ADR 0128) with the app's own lights. Included by app.slang's
// surface resolve, which supplies rp, slope_sky, sky_term_factor and sun_height_k.
// exposed: share of the pixel that is bare ground (no blade, crown, shrub, rock or litter).
float3 soil_ground(int2 px, float3 p, float3 drawn, float exposed, float access, float sunlight, float bare, float3 snow)
{
    float4 s = soil_surface.Load(int3(px, 0));
    float w = s.w * exposed;
    if (w < .001) return drawn;
    float4 m = soil_material.Load(int3(px, 0));
    float ao = length(s.xyz);
    float3 n = s.xyz / max(ao, 1e-3);
    float3 up = normalize(rp.camera.xyz + p);
    // light bounced between the walls of a hollow keeps the soil's colour
    float3 open = ao / (1.0 - m.rgb * (1.0 - ao));
    float3 sky = slope_sky(n, up) * access * sky_term_factor(px, dot(n, up), m.rgb) * open;
    float3 sun = rp.sun_w.rgb * sun_height_k(p) * (saturate(dot(n, rp.sun.xyz)) * m.w * (rp.scale.w > .5 ? sunlight : 1.0));
    return lerp(drawn, bare * m.rgb * (sun + sky) + snow, w);
}
