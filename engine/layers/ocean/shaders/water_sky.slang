// The cloud field varies slowly across the unresolved wave lobe. Sample
// once about the resolved facet, retaining the clear-sky Fresnel integral.
float3 water_sky_light(float3 ray, float3 clear)
{
    if (WATER_FRAME.sky_ratio.w == 0.0) return clear;
    float2 en = float2(dot(ray, atmo_frame.east.xyz), dot(ray, atmo_frame.north.xyz));
    float az = atan2(en.y, en.x) * (16.0 / 6.2831853);
    float mu = saturate(dot(ray, atmo_frame.up.xyz));
    float ring = clamp((1.0 - mu * mu) * 16.0 - .5, 0.0, 15.0);
    int x = int(floor(az)) & 15;
    int y = int(ring) * 16;
    int b = min(y + 16, 240);
    int next = (x + 1) & 15;
    float4 lo = lerp(WATER_FRAME.water_sky[y+x], WATER_FRAME.water_sky[y+next], frac(az));
    float4 hi = lerp(WATER_FRAME.water_sky[b+x], WATER_FRAME.water_sky[b+next], frac(az));
    float4 cloud = lerp(lo, hi, frac(ring));
    return cloud.rgb + cloud.w * clear;
}

// The sky a surface far below the eye mirrors and `sky_radiance` at the eye misses: air scatters
// as 1 / sin(elevation), flattened near the horizon. Zero at the ground; from orbit it is all
// the sky there is, and without it water darkened with the camera's height while land did not.
float3 water_sky_below(float mu)
{
    return WATER_FRAME.sky_below.rgb / (6.2831853 * 0.9 * max(mu, 0.2));
}
