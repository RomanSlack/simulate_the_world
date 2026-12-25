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
    float litter = floor(m.w) / 15.0;
    m.w = saturate(frac(m.w) / .99);
    float ao = length(s.xyz);
    float3 n = s.xyz / max(ao, 1e-3);
    float3 up = normalize(rp.camera.xyz + p);
    // light bounced between the walls of a hollow keeps the soil's colour
    float3 open = ao / (1.0 - m.rgb * (1.0 - ao));
    // The shade at the foot of the tufts is the grass's own. Its canopy publishes how much of the
    // ground's light was direct (grass.surface b); against open ground that gives the sun left.
    // The sky's part of the same shade is not published: taken as half as deep.
    float4 gb = grass_surface.Load(int3(px, 0));
    float2 foot = float2(1.0);
    if (gb.a > .01 && blades < .95)
    {
        const float3 luma = float3(0.2126, 0.7152, 0.0722);
        float3 ng = normalize(terrain_normal.Load(int3(px, 0)).xyz * 2.0 - 1.0);
        if (dot(ng, p) > 0.0) ng = -ng;
        float gs = min(saturate(gb.b / (1.0 - blades)), .98);
        float open_sun = dot(rp.sun_w.rgb, luma) * max(dot(ng, rp.sun.xyz), .02);
        float left = saturate(gs / (1.0 - gs) * dot(rp.sky_w.rgb, luma) * (.6 + .4 * dot(ng, up)) / max(open_sun, 1e-6) * .9);
        foot = lerp(float2(1.0), float2(left * lerp(.55, 1.0, left), lerp(.50, 1.0, left)), saturate(gb.a));
    }
    float3 sky = slope_sky(n, up) * access * open * foot.y * (blades > 0.0 ? float3(1.0) : sky_term_factor(px, dot(n, up), m.rgb));
    float3 sun = rp.sun_w.rgb * sun_height_k(p) * foot.x * (saturate(dot(n, rp.sun.xyz)) * m.w * (rp.scale.w > .5 ? sunlight : 1.0));
    float3 soil = bare * m.rgb * (sun + sky) + snow;
    float3 over = float3(0.0);
    if (blades > 0.0)
    {
        uint2 size;
        vis_depth.GetDimensions(size.x, size.y);
        // the drawn pixel is blades over the old ground. The barest pixel near by shows that ground:
        // take its share out, so the blades keep their own light
        float least = blades;
        float3 ground = surface_ldr.Load(int3(px, 0)).rgb;
        float3 here = ground;
        [unroll] for (int i = 0; i < 12; i++)
        {
            float a = 2.4 * i + .6;
            int2 q = clamp(px + int2(round(float2(cos(a), sin(a)) * (1.2 + .5 * i))), int2(0), int2(size) - 1);
            float b = grass_surface.Load(int3(q, 0)).r;
            if (b < least) { least = b; ground = surface_ldr.Load(int3(q, 0)).rgb; }
        }
        // Inside a tuft no pixel near by is bare, so nothing shows the old ground and the soil
        // would be spread over the blades: there the tuft keeps its own foot.
        w *= 1.0 - smoothstep(.08, .35, least);
        float3 share = 1.0 - (1.0 - blades) * ground / max(here, 1e-4);
        over = drawn * clamp(share, blades, 1.0);
    }
    // Litter and the thatch round the tufts are the grass's own colours: there the relief only
    // lights and shades the ground already drawn.
    float3 n0 = normalize(terrain_normal.Load(int3(px, 0)).xyz * 2.0 - 1.0);
    if (dot(n0, p) > 0.0) n0 = -n0;
    const float3 grey = float3(0.2126, 0.7152, 0.0722);
    float lit_sun = dot(rp.sun_w.rgb * sun_height_k(p), grey) * (rp.scale.w > .5 ? sunlight : 1.0);
    float level = lit_sun * saturate(dot(n0, rp.sun.xyz)) + dot(slope_sky(n0, up), grey);
    float relief = (lit_sun * saturate(dot(n, rp.sun.xyz)) * m.w + dot(slope_sky(n, up) * open, grey)) / max(level, 1e-6);
    float3 floor_ = drawn * lerp(clamp(relief, .25, 1.8), 1.0, blades);
    return lerp(drawn, lerp(over + (1.0 - blades) * soil, floor_, litter * saturate(gb.a)), w);
}
