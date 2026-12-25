// Shades the ground of soil.detail (ADR 0128) with the app's own lights. Included by app.slang's
// surface resolve, which supplies rp, slope_sky, sky_term_factor and sun_height_k.
// blades: share of the pixel that grass blades cover (grass.surface.r). exposed: share of the rest
// that is bare ground (no crown, shrub, rock or litter).
float3 soil_ground(int2 px, float3 p, float3 drawn, float blades, float exposed, float access, float sunlight, float bare, float3 snow)
{
    float4 s = soil_surface.Load(int3(px, 0));
    float w = s.w * exposed;
    if (w < .001 || blades >= .999) return drawn;
    float4 m = soil_material.Load(int3(px, 0));
    float ao = length(s.xyz);
    float3 n = s.xyz / max(ao, 1e-3);
    float3 up = normalize(rp.camera.xyz + p);
    // light bounced between the walls of a hollow keeps the soil's colour
    float3 open = ao / (1.0 - m.rgb * (1.0 - ao));
    float3 sky = slope_sky(n, up) * access * sky_term_factor(px, dot(n, up), m.rgb) * open;
    float3 sun = rp.sun_w.rgb * sun_height_k(p) * (saturate(dot(n, rp.sun.xyz)) * m.w * (rp.scale.w > .5 ? sunlight : 1.0));
    float3 soil = bare * m.rgb * (sun + sky) + snow;
    float3 over = float3(0.0);
    if (blades > 0.0)
    {
        // the drawn pixel is blades over the old ground. The barest pixel near by shows that ground:
        // take its share out, so the blades keep their own light
        float least = blades;
        float3 ground = surface_ldr.Load(int3(px, 0)).rgb;
        float3 here = ground;
        [unroll] for (int i = 0; i < 12; i++)
        {
            float a = 2.4 * i + .6;
            int2 q = px + int2(round(float2(cos(a), sin(a)) * (1.2 + .5 * i)));
            float b = grass_surface.Load(int3(q, 0)).r;
            if (b < least) { least = b; ground = surface_ldr.Load(int3(q, 0)).rgb; }
        }
        float3 share = 1.0 - (1.0 - blades) * ground / max(here, 1e-4);
        over = drawn * (least < .5 ? clamp(share, .5 * blades, 1.0) : float3(blades));
    }
    return lerp(drawn, over + (1.0 - blades) * soil, w);
}
