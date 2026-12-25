// Sun seen past the plants, from the trees' two sun depth maps (ADR 0135; src/pass.rs SUN_DEPTH,
// SUN_NEAR). The sun's disc is 0.533 degrees wide, so what stands d metres up the ray hides it
// only within 0.00465 d of the ray: a shadow is sharp at a stem's foot, a gap in a crown 10 m up
// lays down a round image of the sun 9 cm wide, and a tall tree's edge is soft. Every sample is
// weighed for the disc at its own blocker's distance, so low and high plants mix correctly.
// Included by the resolve after its bindings (tree_depth, tree_near, tree_sun_range, tree_far) and
// far_shadow_read.slang.

static const float SUN_RADIUS = 0.00465;
static const float SUN_MAP_DEPTH_M = 1024.0; // src/pass.rs sun_matrix
static const float SUN_MAP_N = 2048.0;

float sun_map<let Fine : bool>(int2 t)
{
    if (Fine)
        return tree_near.Load(int3(t, 0));
    return tree_depth.Load(int3(t, 0));
}

// q: the receiver in the map's clip space. texel (m). bias: blockers count from x (0) to y (1)
// metres. high: the share hidden by blockers more than a few metres away. Every one of the
// 2 Half x 2 Half texels around the receiver counts, by its distance from the exact point, so
// the edge is smooth: the disc's radius ends at Half - 0.5 texels.
float disc_weight(float r, float dist)
{
    return saturate(r + 0.5 - dist) / (3.14159 * (r * r + 0.0833));
}

// First and last texel of row y nearer than edge to uv.
float2 kernel_row(float2 uv, int y, float edge)
{
    float dy = float(y) - uv.y, w = sqrt(max(edge * edge - dy * dy, 0.0));
    return float2(ceil(uv.x - w), floor(uv.x + w));
}

float disc_hidden<let Fine : bool, let Half : int>(float3 q, float texel, float2 bias, out float high)
{
    high = 0.0;
    float2 uv = (q.xy * float2(0.5, -0.5) + 0.5) * SUN_MAP_N - 0.5;
        // Highest and lowest blocker over every texel the kernel can touch (sun_range.slang). The 25 cm
    // map has none: its kernel is small, and few pixels stand where it alone is read.
    float2 range = Fine ? tree_sun_range.Load(int3(int2(floor(uv)) >> 2, 0)).xy : float2(1.0, 0.0);
    float top = range.x > 0.0 ? (range.x - q.z) * SUN_MAP_DEPTH_M : 0.0;
    if (top <= bias.x)
        return 0.0;
    float low = range.y > 0.0 ? (range.y - q.z) * SUN_MAP_DEPTH_M : 0.0;
    float reach = clamp(SUN_RADIUS / texel * top, 0.5, float(Half) - 0.5);
    // Leaves on every texel, all high enough to count in full, their discs nearly the same size.
    if (low >= max(bias.y, 5.0) && reach - SUN_RADIUS / texel * low < 0.1)
    {
        high = 1.0;
        return 1.0;
    }
    // Texels past the widest disc have weight 0, so the kernel ends there: 4 texels where the
    // blockers are low, 50 only under tall crowns.
    float edge = reach + 0.5;
    int top_y = int(ceil(uv.y - edge)), end_y = int(floor(uv.y + edge));
    float hidden = 0.0, radius = 0.0;
    for (int y = top_y; y <= end_y; y++)
    {
        float2 row = kernel_row(uv, y, edge);
        for (int x = int(row.x); x <= int(row.y); x++)
        {
            int2 t = int2(x, y);
            float z = sun_map<Fine>(t);
            float d = z > 0.0 ? (z - q.z) * SUN_MAP_DEPTH_M : 0.0; // 0: empty, also for ground past the map's depth
            float r = clamp(SUN_RADIUS / texel * d, 0.5, float(Half) - 0.5);
            float w = disc_weight(r, length(float2(t) - uv)) * smoothstep(bias.x, bias.y, d);
            hidden += w;
            radius += w * r;
            high += w * smoothstep(1.5, 5.0, d);
        }
    }
    if (hidden <= 0.0)
        return 0.0;
    // A small disc's weights sum to more or less than one by where the point lies in its texel.
    float sum = 0.0;
    for (int y = top_y; y <= end_y; y++)
    {
        float2 row = kernel_row(uv, y, edge);
        for (int x = int(row.x); x <= int(row.y); x++)
            sum += disc_weight(radius / hidden, length(float2(int2(x, y)) - uv));
    }
    high = saturate(high / sum);
    return saturate(hidden / sum);
}

// p: camera-relative ECEF. on_plant: the receiver is a leaf or wood, whose own shader holds the
// nearest leaves already.
// The matrices come as values: naga rejects a uniform's
// pointer that lives across these branches.
float plant_sun(float3 p, float4x4 to_sun, float4x4 to_near, bool on_plant, out float high_cover)
{
    high_cover = 0.0;
    if (to_sun[3][3] == 0.0)
        return 1.0;
    float hidden = 0.0;
    float3 q = mul(to_near, float4(p, 1.0)).xyz;
    float fine = to_near[3][3] == 0.0 ? 0.0 : 1.0 - smoothstep(0.80, 0.97, max(abs(q.x), abs(q.y)));
    if (fine > 0.0)
        hidden = disc_hidden<true, 4>(q, 56.0 / SUN_MAP_N, on_plant ? float2(0.36, 0.92) : float2(0.008, 0.03), high_cover);
    q = mul(to_sun, float4(p, 1.0)).xyz;
    float edge = max(abs(q.x), abs(q.y));
    if (fine < 1.0 && edge < 0.998)
    {
        float high;
        float h = disc_hidden<false, 2>(q, 512.0 / SUN_MAP_N, on_plant ? float2(0.36, 0.92) : float2(0.025, 0.13), high);
        float w = 1.0 - smoothstep(0.84, 0.998, edge);
        hidden = lerp(h * w, hidden, fine);
        high_cover = lerp(high * w, high_cover, fine);
    }
    return 1.0 - hidden;
}

// Past the 25 cm map: the broadleaves' rings of leaf optical depth. A crown must not shade
// itself twice (its own leaves store their depth), so on plants only leaves well up the ray count.
// up_sun: sine of the sun's elevation.
float far_plant_sun(float3 p, float4x4 to_sun, float4x4 to_far, float up_sun, bool on_plant)
{
    if (to_far[3][3] == 0.0)
        return 1.0;
    float2 m = abs(mul(to_sun, float4(p, 1.0)).xy);
    float far = smoothstep(0.84, 0.998, max(m.x, m.y));
    if (far <= 0.0)
        return 1.0;
    float2 rise = on_plant ? float2(8.0, 16.0) * max(up_sun, 0.05) : float2(-1.5, 0.5);
    return lerp(1.0, far_tree_sun(tree_far, substrate_sampler, mul(to_far, float4(p, 1.0)).xyz, rise), far);
}
