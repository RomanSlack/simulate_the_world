// ADR 0075. The caller supplies a camera-relative terrain wind grid.
// Clamp before indexing even for lanes outside the full-speed border.
float wind_sample(uint2 p)
{
    return WIND_GRID[2u + 2u*p.y + p.x/4u][p.x & 3u];
}

float wind_fraction(float3 root)
{
    float2 d = float2(dot(WIND_GRID[0].xyz,root),dot(WIND_GRID[1].xyz,root));
    float weight = saturate(2.5 - max(abs(d.x),abs(d.y)));
    if (weight == 0.) return 1.;
    float2 p = clamp(d + float2(WIND_GRID[0].w,WIND_GRID[1].w),0.,6.9999);
    uint2 a = uint2(p);
    float2 f = frac(p);
    float lo = lerp(wind_sample(a), wind_sample(a + uint2(1,0)), f.x);
    float hi = lerp(wind_sample(a + uint2(0,1)), wind_sample(a + uint2(1,1)), f.x);
    return lerp(1.,lerp(lo,hi,f.y),weight);
}
