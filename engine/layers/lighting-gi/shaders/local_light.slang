// lighting.local (ADR 0115): what the plants, stones and ground within a few metres do to
// the ambient light of every pixel, whichever layer drew it.
//
// fs_gather: visibility bitmask (Therrien, Levesque and Gilbert, "Screen Space Indirect
//   Lighting with Visibility Bitmask", 2023) over the depth buffer: each depth sample hides
//   the arc between its front and its back (`thickness`), so light passes behind a blade or
//   a leaf instead of being cut off as by a wall. Sectors are equal steps of the slice's
//   cosine-weighted arc (the closed form of GTAO, Jimenez et al. 2016), so visibility is
//   popcount / 32 and each newly hidden sector brings the radiance of what hides it (one
//   bounce, in colour, already shadowed by the sun and the clouds).
// fs_apply: depth-aware 4 x 4 average (the noise tiles at 4 x 4), then multiplies
//   `color.hdr`: ambient part x (visibility + bounce / sky radiance), direct part x 1.
//
// `color.hdr`.a (app.surface_resolve): ambient share of the pixel's luminance, + 2 where a
// leaf or a stem covers the pixel (lit from both sides, no useful surface normal).

struct LocalUniform
{
    float4x4 inv_view_proj; // camera-relative clip -> position (this frame's jittered view)
    float4 sky;    // rgb: mean sky radiance in color.hdr units; w: 1 on, 0 off
    float4 camera; // xyz: camera ECEF, for the local up; w: rad per pixel
    float4 radius; // x: radius per metre of distance, y: min m, z: max m, w: max px
    float4 thick;  // x: ground m, y: plant m, z: per metre of distance, w: strength of the bounce
    uint4 size;    // xy: render size, z: frame, w: steps per side
};

[[vk::binding(0, 0)]] ConstantBuffer<LocalUniform> lu;
[[vk::binding(1, 0)]] Texture2D<float> vis_depth;
[[vk::binding(2, 0)]] Texture2D<float4> color;
[[vk::binding(3, 0)]] Texture2D<float4> terrain_normal;
[[vk::binding(4, 0)]] Texture2D<float4> gathered;
[[vk::binding(5, 0)]] Texture2D<float2> share_plant; // fs_share: ambient share, 1 on plants

#include "halfres.slang"

static const float PI = 3.14159265;
static const uint SLICES = 2u;
static const int HALF_TAPS = 4;

struct VsOut
{
    float4 pos : SV_Position;
};

[shader("vertex")]
VsOut vs_full(uint vid : SV_VulkanVertexID)
{
    VsOut o;
    float2 uv = float2(float((vid << 1) & 2), float(vid & 2));
    o.pos = float4(uv * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

float3 position(int2 px, float depth)
{
    float2 ndc = float2((float(px.x) + 0.5) / float(lu.size.x) * 2.0 - 1.0, 1.0 - (float(px.y) + 0.5) / float(lu.size.y) * 2.0);
    float4 p = mul(lu.inv_view_proj, float4(ndc, depth, 1.0));
    return p.xyz / p.w;
}

// Reach of the gather in pixels at distance d.
float reach_px(float d)
{
    return min(clamp(d * lu.radius.x, lu.radius.y, lu.radius.z) / (d * lu.camera.w), lu.radius.w);
}

// Normal of the surface at the pixel, from the nearer neighbour on each axis.
float3 leaf_normal(int2 px, float3 p, float depth)
{
    float3 e[2];
    [unroll] for (int a = 0; a < 2; ++a)
    {
        int2 o = a == 0 ? int2(1, 0) : int2(0, 1);
        float z0 = vis_depth.Load(int3(max(px - o, int2(0, 0)), 0));
        float z1 = vis_depth.Load(int3(min(px + o, int2(lu.size.xy) - 1), 0));
        bool fwd = abs(z1 - depth) < abs(z0 - depth);
        e[a] = position(fwd ? px + o : px - o, max(fwd ? z1 : z0, 1e-30)) - p;
    }
    float3 n = cross(e[0], e[1]);
    float len = length(n);
    return len > 0.0 ? n / len : float3(0.0, 0.0, 0.0);
}

// Integral of cos(t - g) |sin t| from 0 to h (signed), the GTAO arc, with (cg, sg) the cosine and
// sine of g and c2 = cos(2 h - g).
float arc(float h, float c2, float cg, float sg)
{
    return 0.25 * ((h < 0.0 ? c2 - cg : cg - c2) + 2.0 * abs(h) * sg);
}

// The arc up to the direction `q` (x along the view direction, y along the slice), clamped to
// lo..hi = g -+ pi / 2, where cos(2 h - g) = -cg. `h` returns the direction's own angle.
float arc_to(float2 q, float lo, float hi, float cg, float sg, out float h)
{
    h = atan2(q.y, q.x);
    float c2 = ((q.x * q.x - q.y * q.y) * cg + 2.0 * q.x * q.y * sg) / max(dot(q, q), 1e-20);
    float k = clamp(h, lo, hi);
    return arc(k, k == h ? c2 : -cg, cg, sg);
}

uint pcg(uint v)
{
    uint s = v * 747796405u + 2891336453u;
    uint w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}

// Ranks 0..15 of a 4 x 4 tile, every 4 x 4 window holding each once.
float tile(uint2 px, uint k)
{
    uint x = (px.x + k) & 3u, y = (px.y + (k >> 2u)) & 3u;
    uint b = ((x ^ y) & 1u) * 8u + (y & 1u) * 4u + (((x ^ y) >> 1u) & 1u) * 2u + ((y >> 1u) & 1u);
    return float(b) / 16.0;
}

// Light factor of the pixel, a: its ambient share. `cell` picks the sample pattern in the 4 x 4 tile.
float4 gather(int2 px, uint2 cell)
{
    float depth = vis_depth.Load(int3(px, 0));
    if (depth <= 0.0 || lu.sky.w < 0.5)
        return float4(1.0, 1.0, 1.0, 1.0);
    float3 p = position(px, depth);
    float d = length(p);
    float r_px = reach_px(d);
    // Out of sight below three pixels: nothing left to resolve.
    float fade = saturate((r_px - 3.0) / 5.0);
    if (fade <= 0.0)
        return float4(1.0, 1.0, 1.0, 1.0);
    float r_m = r_px * d * lu.camera.w;
    float3 v = -p / d;
    float3 up = normalize(p + lu.camera.xyz);
    float own = color.Load(int3(px, 0)).a;
    bool plant = own > 1.5;
    float4 tn = terrain_normal.Load(int3(px, 0));
    float3 n = up;
    if (!plant && tn.w > 0.5)
    {
        n = normalize(tn.xyz * 2.0 - 1.0);
        if (dot(n, v) < 0.0)
            n = normalize(n - v * (dot(n, v) - 0.01));
    }
    // A leaf is lit from both sides: the rest of the same leaf hides nothing.
    float3 leaf = plant ? leaf_normal(px, p, depth) : float3(0.0, 0.0, 0.0);
    // Screen axes at the pixel, as directions.
    float3 dx = normalize(position(px + int2(1, 0), depth) - p);
    float3 dy = normalize(position(px + int2(0, 1), depth) - p);

    uint frame = lu.size.z & 63u;
    float golden = 0.61803399 * float(frame);
    float ang = frac(tile(cell, 0u) + golden);
    float jit = frac(tile(cell, 6u) + 0.5 / 16.0 + golden * 1.32471796);
    float edge = frac(tile(cell, 11u) + golden * 1.7548777);
    uint steps = max(lu.size.w, 1u);

    float vis = 0.0, wsum = 0.0;
    float3 bounce = float3(0.0, 0.0, 0.0);
    for (uint s = 0u; s < SLICES; ++s)
    {
        float phi = (float(s) + ang) * PI / float(SLICES);
        float2 dir = float2(cos(phi), sin(phi));
        float3 t = dx * dir.x + dy * dir.y;
        t = normalize(t - v * dot(t, v));
        float3 axis = cross(t, v);
        float3 pn = n - axis * dot(n, axis);
        float w = max(length(pn), 1e-4);
        float cg = clamp(dot(pn, v) / w, -1.0, 1.0);
        float sgn = dot(pn, t) < 0.0 ? -1.0 : 1.0;
        float g = sgn * acos(cg), sg = sgn * sqrt(1.0 - cg * cg);
        float lo = g - 0.5 * PI, hi = g + 0.5 * PI;
        float a0 = arc(lo, -cg, cg, sg);
        float inv = 32.0 / max(arc(hi, -cg, cg, sg) - a0, 1e-4);
        uint hidden = 0u;
        float3 from = float3(0.0, 0.0, 0.0);
        for (uint k = 0u; k < 2u * steps; ++k)
        {
            float side = (k & 1u) == 0u ? 1.0 : -1.0;
            float x = (float(k >> 1u) + jit) / float(steps);
            float2 off = dir * (side * (1.0 + (r_px - 1.0) * x * x));
            int2 q = px + int2(round(off));
            bool ok = all(q >= int2(0, 0)) && all(q < int2(lu.size.xy)) && any(q != px);
            float z = ok ? vis_depth.Load(int3(q, 0)) : 0.0;
            if (z > 0.0)
            {
                float3 e = position(q, z) - p;
                float len = length(e);
                if (len < r_m * (0.75 + 0.5 * edge) && len > 1e-5)
                {
                    float4 c = color.Load(int3(q, 0));
                    bool same = plant && c.a > 1.5 && abs(dot(leaf, e)) < lu.thick.y + 0.15 * len;
                    float th = (c.a > 1.5 ? lu.thick.y : lu.thick.x) + lu.thick.z * d;
                    // Front and back of the sample: angles from the view direction, signed along the slice.
                    float2 f = float2(dot(e, v), dot(e, t));
                    float hf, hb;
                    float af = arc_to(f, lo, hi, cg, sg, hf);
                    float ab = arc_to(float2(f.x - th, f.y), lo, hi, cg, sg, hb);
                    // A sample straight behind the pixel wraps past pi: it hides nothing above.
                    if (!same && abs(hf - hb) < PI)
                    {
                        float c0 = (min(af, ab) - a0) * inv, c1 = (max(af, ab) - a0) * inv;
                        uint b0 = uint(clamp(floor(c0 + edge), 0.0, 32.0));
                        uint b1 = uint(clamp(floor(c1 + edge), 0.0, 32.0));
                        if (b1 > b0)
                        {
                            uint m = (b1 - b0 >= 32u ? 0xffffffffu : ((1u << (b1 - b0)) - 1u)) << b0;
                            uint fresh = m & ~hidden;
                            hidden |= m;
                            from += min(c.rgb, 8.0 * lu.sky.rgb) * float(countbits(fresh));
                        }
                    }
                }
            }
        }
        vis += w * (1.0 - float(countbits(hidden)) / 32.0);
        bounce += from * (w / 32.0);
        wsum += w;
    }
    vis /= wsum;
    bounce /= wsum;
    float3 k = vis + lu.thick.w * bounce / max(lu.sky.rgb, float3(1e-12, 1e-12, 1e-12));
    // The ambient share travels along: fs_apply blends into color.hdr and cannot read it.
    return float4(lerp(float3(1.0, 1.0, 1.0), k, fade), saturate(plant ? own - 2.0 : own));
}

[shader("fragment")]
float4 fs_gather(VsOut i) : SV_Target0
{
    int2 px = int2(i.pos.xy);
    return gather(px, uint2(px));
}

// Half resolution (ADR 0308): rgb light factor, a key of the pixel it was gathered on.
[shader("fragment")]
float4 fs_gather_half(VsOut i) : SV_Target0
{
    uint2 h = uint2(i.pos.xy);
    int2 px = int2(half_pick(h, lu.size.z, lu.size.xy));
    float depth = vis_depth.Load(int3(px, 0));
    if (depth <= 0.0 || lu.sky.w < 0.5)
        return float4(1.0, 1.0, 1.0, HALF_KEY_NONE);
    return float4(gather(px, h).rgb, half_key(length(position(px, depth)), color.Load(int3(px, 0)).a > 1.5));
}

// fs_apply_half blends into color.hdr and cannot read its alpha: keep the two facts it needs.
[shader("fragment")]
float2 fs_share(VsOut i) : SV_Target0
{
    float own = color.Load(int3(int2(i.pos.xy), 0)).a;
    bool plant = own > 1.5;
    return float2(saturate(plant ? own - 2.0 : own), plant ? 1.0 : 0.0);
}

[shader("fragment")]
float4 fs_apply_half(VsOut i) : SV_Target0
{
    int2 px = int2(i.pos.xy);
    float depth = vis_depth.Load(int3(px, 0));
    if (depth <= 0.0 || lu.sky.w < 0.5)
        return float4(1.0, 1.0, 1.0, 1.0);
    float2 sp = share_plant.Load(int3(px, 0));
    float d = length(position(px, depth));
    // Faded out here and at every neighbour near enough in depth to count.
    if (reach_px(0.97 * d) <= 3.0)
        return float4(1.0, 1.0, 1.0, 1.0);
    float own = half_key(d, sp.y > 0.5);
    if (own == HALF_KEY_NONE)
        return float4(1.0, 1.0, 1.0, 1.0);
    int2 lim = int2((lu.size.xy + 1u) / 2u) - 1;
    int2 first = half_first(px, HALF_TAPS);
    float4 acc = float4(0.0, 0.0, 0.0, 0.0);
    for (int j = 0; j < HALF_TAPS * HALF_TAPS; ++j)
    {
        float4 g = gathered.Load(int3(clamp(first + int2(j % HALF_TAPS, j / HALF_TAPS), int2(0, 0), lim), 0));
        acc += float4(g.rgb, 1.0) * half_weight(own, g.a);
    }
    return float4(1.0 - sp.x + sp.x * acc.rgb / max(acc.a, 1e-6), 1.0);
}

[shader("fragment")]
float4 fs_apply(VsOut i) : SV_Target0
{
    int2 px = int2(i.pos.xy);
    float depth = vis_depth.Load(int3(px, 0));
    if (depth <= 0.0 || lu.sky.w < 0.5)
        return float4(1.0, 1.0, 1.0, 1.0);
    // Faded out here and at every neighbour near enough in depth to count.
    if (reach_px(0.97 * length(position(px, depth))) <= 3.0)
        return float4(1.0, 1.0, 1.0, 1.0);
    float share = gathered.Load(int3(px, 0)).a;
    float4 acc = float4(0.0, 0.0, 0.0, 0.0);
    float ws = 0.0;
    int2 lim = int2(lu.size.xy) - 1;
    for (int j = 0; j < 16; ++j)
    {
        int2 q = clamp(px + int2(j & 3, j >> 2) - int2(1, 1), int2(0, 0), lim);
        float z = vis_depth.Load(int3(q, 0));
        // Relative depth difference (reversed Z: view depth ~ 1 / z).
        float w = z > 0.0 ? saturate(1.0 - abs(depth / z - 1.0) * 60.0) + 1e-4 : 0.0;
        acc += gathered.Load(int3(q, 0)) * w;
        ws += w;
    }
    acc /= max(ws, 1e-6);
    return float4(1.0 - share + share * acc.rgb, 1.0);
}
