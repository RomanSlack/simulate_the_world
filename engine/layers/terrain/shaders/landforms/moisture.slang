// The one wetness of bare ground. Twin of src/landforms/moisture.rs: the numbers, their sources and the
// tests live there. Pure functions, no bindings. The scores come from the caller: positive is wetter.

// Ground codes in the order of `Ground` in src/landforms/site.rs.
bool wet_is_rock(uint ground) { return ground < 3u; }

float wet_darkness(float s) { return (1.0 - exp(-7.5 * s)) / (1.0 - exp(-7.5)); }
float wet_from_darkness(float d) { return -log(1.0 - saturate(d) * (1.0 - exp(-7.5))) / 7.5; }

float wet_rank(float z) { return 1.0 / (1.0 + exp(-0.07056 * z * z * z - 1.5976 * z)); }

// Squared weights: drainage, shade, hollow, patch.
float4 wet_shares(float m)
{
    float t = smoothstep(0.45, 0.65, m);
    float d = 0.105 + 0.463 * t;
    float s = 0.185 - 0.060 * t;
    float r = 0.5 * (1.0 - d - s);
    return float4(d, s, r, r);
}

// Mean wetness (x) and mean darkness (y) of the ground in a pixel whose surroundings have the mean m.
// known: how much of each score the pixel resolves. Coarse levels must darken by y, not by
// wet_darkness(m): that is darker than the mean of their own detail.
float2 wet_spread(float m, float4 z, float4 known)
{
    if (m <= 0.0) return float2(0.0);
    if (m >= 1.0) return float2(1.0);
    float4 w = wet_shares(m);
    float a = (1.0 - m) / m;
    float widest = sqrt(max(m / (2.0 - m) - m * m, 1e-9));
    float b = min(0.88 * m * exp(-2.94 * m) / widest, 0.9);
    float g = dot(sqrt(w) * known, z);
    float sd = sqrt(max(1.0 - dot(w, known * known), 0.0));
    const float X[5] = { 0.0, 1.3556262, -1.3556262, 2.85697, -2.85697 };
    const float P[5] = { 0.5333333, 0.2220759, 0.2220759, 0.0112574, 0.0112574 };
    float2 o = float2(0.0);
    [unroll]
    for (int k = 0; k < 5; k++)
    {
        float s = m + b * (pow(wet_rank(g + sd * X[k]), a) - m);
        o += P[k] * float2(s, wet_darkness(s));
    }
    return o;
}

// What is always full of water: x the mean left for wet_spread, y the cover to draw.
float2 wet_sources(float m, float cover, float mean)
{
    if (mean <= 0.0) return float2(m, 0.0);
    if (mean >= m) return float2(0.0, cover * m / mean);
    return float2((m - mean) / (1.0 - mean), cover);
}

// Linear diffuse reflectance at darkness d.
float3 wet_colour(float3 dry, float d, uint ground)
{
    if (wet_is_rock(ground))
        return lerp(dry, 0.525 * dry / (1.0 - 0.475 * dry), d);
    // 3 shale, 4 till, 5 colluvium; 6 alluvium, 7 lake beds, 8 playa; 9 sand
    float power = ground < 6u ? 1.28 : ground < 9u ? 1.67 : 1.41;
    return pow(max(dry, float3(1e-4)), float3(1.0 + (power - 1.0) * d));
}

// Share under a closed film of water (x) and roughness (y).
float2 wet_gloss(float s, float rough, uint ground)
{
    float film = wet_is_rock(ground) ? smoothstep(0.35, 0.90, s) : smoothstep(0.80, 1.0, s);
    return float2(film, lerp(rough, min(rough, 0.21), film));
}
