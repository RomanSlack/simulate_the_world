// Sun seen past the plants, from the trees' two sun depth maps (ADR 0135; src/pass.rs SUN_DEPTH,
// SUN_NEAR). The sun's disc is 0.533 degrees wide, so what stands d metres up the ray hides it
// only within 0.00465 d of the ray: a shadow is sharp at a stem's foot, a gap in a crown 10 m up
// lays down a round image of the sun 9 cm wide, and a tall tree's edge is soft. Every sample is
// weighed for the disc at its own blocker's distance, so low and high plants mix correctly.
// Included by the resolve after its bindings (rp.tree_sun, tree_depth, rp.tree_near, tree_near, rp.tree_far, tree_far) and far_shadow_read.slang.

static const float SUN_RADIUS = 0.00465;
static const float SUN_MAP_DEPTH_M = 1024.0; // src/pass.rs sun_matrix
static const float SUN_MAP_N = 2048.0;

// q: the receiver in the map's clip space. half_m: the map's half extent. reach: the farthest
// blocker whose penumbra is resolved (m). bias: blockers count from x (0) to y (1) metres.
// high: the share hidden by blockers more than a few metres away.
float disc_hidden(Texture2D<float> map, float3 q, float half_m, float reach, float2 bias, int taps, out float high)
{
    high = 0.0;
    float texel = 2.0 * half_m / SUN_MAP_N;
    float floor_r = 0.85 * texel;
    float R = max(SUN_RADIUS * reach, floor_r);
    float2 uv = (q.xy * float2(0.5, -0.5) + 0.5) * SUN_MAP_N;
    float2 dir = float2(1.0, 0.0);
    float hidden = 0.0;
    for (int i = 0; i < taps; i++)
    {
        // Rings evenly spaced in radius, one tap each: weight by area.
        float f = (float(i) + 0.5) / float(taps);
        float d = (map.Load(int3(int2(floor(uv + dir * (f * R / texel))), 0)) - q.z) * SUN_MAP_DEPTH_M;
        float r = clamp(SUN_RADIUS * d, floor_r, R);
        float w = 2.0 * f * R * R / (float(taps) * r * r) * saturate((r / R - f) * float(taps) + 0.5) * smoothstep(bias.x, bias.y, d);
        hidden += w;
        high += w * smoothstep(1.5, 5.0, d);
        dir = float2(dir.x * -0.737369 - dir.y * 0.675490, dir.x * 0.675490 + dir.y * -0.737369); // golden angle
    }
    high = saturate(high);
    return saturate(hidden);
}

// p: camera-relative ECEF. on_plant: the receiver is a leaf or wood, whose own shader holds the
// nearest leaves already.
float plant_sun(float3 p, bool on_plant, out float high_cover)
{
    high_cover = 0.0;
    if (rp.tree_sun[3][3] == 0.0)
        return 1.0;
    // Crowns 25 m up the vertical are 25 m / sin(elevation) up the ray.
    float reach = 25.0 / max(dot(rp.sun.xyz, normalize(rp.camera.xyz)), 0.15);
    float hidden = 0.0;
    float3 q = mul(rp.tree_near, float4(p, 1.0)).xyz;
    float fine = 1.0 - smoothstep(0.80, 0.97, max(abs(q.x), abs(q.y)));
    if (fine > 0.0)
        hidden = disc_hidden(tree_near, q, 28.0, min(reach, 45.0), on_plant ? float2(0.36, 0.92) : float2(0.008, 0.03), 40, high_cover);
    q = mul(rp.tree_sun, float4(p, 1.0)).xyz;
    float edge = max(abs(q.x), abs(q.y));
    if (fine < 1.0 && edge < 0.998)
    {
        float high;
        float h = disc_hidden(tree_depth, q, 256.0, reach, on_plant ? float2(0.36, 0.92) : float2(0.025, 0.13), 12, high);
        float w = 1.0 - smoothstep(0.84, 0.998, edge);
        hidden = lerp(h * w, hidden, fine);
        high_cover = lerp(high * w, high_cover, fine);
    }
    return 1.0 - hidden;
}

// Past the 25 cm map: the broadleaves' rings of leaf optical depth. A crown must not shade
// itself twice (its own leaves store their depth), so on plants only leaves well up the ray count.
float far_plant_sun(float3 p, bool on_plant)
{
    if (rp.tree_far[3][3] == 0.0)
        return 1.0;
    float2 m = abs(mul(rp.tree_sun, float4(p, 1.0)).xy);
    float far = smoothstep(0.84, 0.998, max(m.x, m.y));
    if (far <= 0.0)
        return 1.0;
    float s = max(dot(rp.sun.xyz, normalize(rp.camera.xyz)), 0.05);
    float2 rise = on_plant ? float2(8.0, 16.0) * s : float2(-1.5, 0.5);
    return lerp(1.0, far_tree_sun(tree_far, substrate_sampler, mul(rp.tree_far, float4(p, 1.0)).xyz, rise), far);
}
