// Near-ground relief of bare soil (ADR 0128): planet-fixed clipmap tiles of height and colour,
// ray marched per pixel with their own sun shadow and sky occlusion.
//
//   soil_bake  fills tiles of 64 x 64 texels (soil_gen.slang)
//   soil_main  per pixel: hit, normal, reflectance, sky and sun visibility
//
// No `continue` or `break` in loops (they hung the L40S after naga, journal 2026-12-10).

#include "include/soil_gen.slang"

static const int LEVELS = 8;       // texel 0.49 mm x 2^level
static const int SIZE = 2048;      // texels a side of a level (32 x 32 tiles)
static const int TILE = 64;
static const float TOP = 0.090;    // m above and below the terrain surface the relief stays in
static const float BOTTOM = -0.060;

struct SoilFrame
{
    float4 c2e[3];     // rows: camera axes -> region ENU
    float4 e2w[3];     // rows: region ENU -> ECEF axes
    float4 proj;       // tan(fov_x / 2), tan(fov_y / 2), near (m), pixel angle (rad)
    float4 res;        // w, h, 1 / w, 1 / h
    float4 sun;        // xyz: direction to the sun (ENU), w: 1 on
    int4 cam;          // camera in finest units (region plane), its fraction (f32 bits)
    float4 range;      // fade start, fade end (m), 0, 0
};

struct Job { int4 at; Soil corner[4]; };   // level, tile x, tile y, region seed; SW SE NW NE

[[vk::binding(0, 0)]] ConstantBuffer<SoilFrame> F;
[[vk::binding(1, 0)]] StructuredBuffer<Job> jobs;
[[vk::binding(2, 0)]] [[vk::image_format("r32f")]] WTexture2D<float> height_w;
[[vk::binding(3, 0)]] [[vk::image_format("rgba8")]] WTexture2D<float4> colour_w;
[[vk::binding(4, 0)]] Texture2D<float> height;          // levels stacked: 2 across, 4 down
[[vk::binding(5, 0)]] Texture2D<float4> colour;         // sqrt of reflectance and of the litter share
[[vk::binding(6, 0)]] StructuredBuffer<int4> pages;     // per level and slot: tile x, tile y, 1 = baked
[[vk::binding(7, 0)]] Texture2D<float> vis_depth;
[[vk::binding(8, 0)]] Texture2D<float4> terrain_normal;
[[vk::binding(9, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> out_surface;
[[vk::binding(10, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> out_material;

int2 level_origin(int L) { return int2(L & 1, L >> 1) * SIZE; }

Soil soil_mix(Soil a, Soil b, float w)
{
    Soil s;
    s.dry = lerp(a.dry, b.dry, w); s.tex = lerp(a.tex, b.tex, w);
    s.crust = lerp(a.crust, b.crust, w); s.lith = lerp(a.lith, b.lith, w);
    return s;
}

[shader("compute")]
[numthreads(8, 8, 1)]
void soil_bake(uint3 gid : SV_GroupID, uint3 lid : SV_GroupThreadID)
{
    Job j = jobs[gid.y];
    int L = j.at.x;
    int2 tx = int2(int(gid.x) & 7, int(gid.x) >> 3) * 8 + int2(lid.xy);
    int2 texel = j.at.yz * TILE + tx;
    float2 w = (float2(tx) + 0.5) / float(TILE);
    Soil s = soil_mix(soil_mix(j.corner[0], j.corner[1], w.x), soil_mix(j.corner[2], j.corner[3], w.x), w.y);
    Ground g = soil_eval((texel << L) + ((1 << L) >> 1), UNIT * float(1 << L), s, uint(j.at.w));
    int2 at = level_origin(L) + (texel & (SIZE - 1));
    height_w.Store(uint2(at), g.h);
    colour_w.Store(uint2(at), sqrt(float4(g.rgb, g.litter)));
}

// ------------------------------------------------------------------ sampling
// xy: metres from the camera in the region plane. Integer camera, so no large floats.
float2 texel_of(float2 xy, int L, out int2 base)
{
    int m = (1 << L) - 1;
    float s = 1.0 / float(1 << L);
    float2 u = (float2(F.cam.xy & m) + asfloat(F.cam.zw) + xy * 2048.0) * s - 0.5;
    float2 fl = floor(u);
    base = (F.cam.xy >> L) + int2(fl);
    return u - fl;
}

float height_at(float2 xy, int L)
{
    int2 b;
    float2 f = texel_of(xy, L, b);
    int2 o = level_origin(L);
    int2 p = b & (SIZE - 1), q = (b + 1) & (SIZE - 1);
    float a = height.Load(int3(o + p, 0)), c = height.Load(int3(o + int2(q.x, p.y), 0));
    float d = height.Load(int3(o + int2(p.x, q.y), 0)), e = height.Load(int3(o + q, 0));
    return lerp(lerp(a, c, f.x), lerp(d, e, f.x), f.y);
}
float height_near(float2 xy, int L)
{
    int2 b;
    float2 f = texel_of(xy, L, b);
    b += int2(f.x > 0.5 ? 1 : 0, f.y > 0.5 ? 1 : 0);
    return height.Load(int3(level_origin(L) + (b & (SIZE - 1)), 0));
}
float4 colour_at(float2 xy, int L)
{
    int2 b;
    float2 f = texel_of(xy, L, b);
    int2 o = level_origin(L);
    int2 p = b & (SIZE - 1), q = (b + 1) & (SIZE - 1);
    float4 a = colour.Load(int3(o + p, 0)), c = colour.Load(int3(o + int2(q.x, p.y), 0));
    float4 d = colour.Load(int3(o + int2(p.x, q.y), 0)), e = colour.Load(int3(o + q, 0));
    return lerp(lerp(a * a, c * c, f.x), lerp(d * d, e * e, f.x), f.y);
}
bool baked(float2 xy, int L)
{
    int2 b;
    texel_of(xy, L, b);
    int2 t = b >> 6;
    int4 e = pages[L * 1024 + (t.y & 31) * 32 + (t.x & 31)];
    return e.z == 1 && e.x == t.x && e.y == t.y;
}
// the level whose window holds xy, at least L: a wrapped window would show some other place
int level_in(float2 xy, int L)
{
    float reach = max(abs(xy.x), abs(xy.y)) / 0.46;
    return clamp(int(ceil(log2(max(reach, 1e-3)))), L, LEVELS - 1);
}
float relief(float2 xy, int L, float w) { return w <= 0.0 ? height_at(xy, L) : lerp(height_at(xy, L), height_at(xy, L + 1), w); }

float3 enu(float3 v) { return float3(dot(F.c2e[0].xyz, v), dot(F.c2e[1].xyz, v), dot(F.c2e[2].xyz, v)); }
float3 to_ecef(float3 v) { return float3(dot(F.e2w[0].xyz, v), dot(F.e2w[1].xyz, v), dot(F.e2w[2].xyz, v)); }
float3 from_ecef(float3 w) { return F.e2w[0].xyz * w.x + F.e2w[1].xyz * w.y + F.e2w[2].xyz * w.z; }

[shader("compute")]
[numthreads(8, 8, 1)]
void soil_main(uint3 gid : SV_DispatchThreadID)
{
    int2 px = int2(gid.xy);
    if (px.x >= int(F.res.x) || px.y >= int(F.res.y)) return;
    float4 surf = float4(0.0);
    float4 mat = float4(0.0);
    float z = vis_depth.Load(int3(px, 0));
    float4 tn = terrain_normal.Load(int3(px, 0));
    if (z > 0.0 && tn.w > 0.9 && F.sun.w > 0.5)
    {
        float2 ndc = float2((float(px.x) + 0.5) * F.res.z * 2.0 - 1.0, 1.0 - (float(px.y) + 0.5) * F.res.w * 2.0);
        float zf = F.proj.z / z;
        float3 p0 = enu(float3(ndc.x * F.proj.x * zf, ndc.y * F.proj.y * zf, -zf));
        float d0 = length(p0);
        float3 dir = p0 / d0;
        float3 nb = normalize(from_ecef(tn.xyz * 2.0 - 1.0));
        if (dot(nb, dir) > 0.0) nb = -nb;
        float weight = (1.0 - smoothstep(F.range.x, F.range.y, d0)) * smoothstep(0.55, 0.75, nb.z);
        // The relief stands on the terrain plane along its normal: height a (t - d0), over the plane
        // point the normal leads down to (region x, y)
        float a = min(dot(nb, dir), -1e-3);
        float2 slide = dir.xy - a * nb.xy;
        float lat = length(slide);
        // level whose texel matches the pixel, at least the finest that is baked here
        float foot = d0 * F.proj.w;
        // and coarse enough to lie inside its window (0.46 m x 2^level), with a blend at the edge
        float reach = max(abs(p0.x), abs(p0.y)) / 0.46;
        float inner = max(ceil(log2(max(reach, 1e-3))), 0.0);
        float lf = max(log2(foot * 2048.0) - 0.7, inner + smoothstep(0.80, 0.99, reach * exp2(-inner)));
        lf = clamp(lf, 0.0, float(LEVELS) - 1.001);
        int L = int(lf);
        bool ok = false;
        for (int i = 0; i < LEVELS; i++)
        {
            if (!ok && L < LEVELS) { if (baked(p0.xy, L)) ok = true; else { L++; lf = float(L); } }
        }
        if (weight > 0.0 && ok)
        {
            float w = L + 1 < LEVELS && baked(p0.xy, L + 1) ? frac(lf) : 0.0;
            float texel = UNIT * exp2(lf);
            // march: the step is the clearance over the steepest slope the relief is likely to
            // have, never less than about a texel; then a secant step
            float t = max(d0 + TOP / a, 0.02);
            float t1 = d0 + BOTTOM / a;
            float tp = t, cp = TOP;
            float ch = 0.0;
            bool hit = false;
            float down = -a + 1.7 * lat;
            for (int i = 0; i < 40 && !hit; i++)
            {
                float zr = a * (t - d0);
                ch = zr - relief(p0.xy + slide * (t - d0), L, w);
                if (ch <= 0.0 || t >= t1) hit = true;
                else { tp = t; cp = ch; t += max(ch / down, 0.9 * texel / max(lat, 0.15)); }
            }
            if (ch < 0.0 && t > tp)
            {
                for (int i = 0; i < 4; i++)
                {
                    float tm = lerp(tp, t, clamp(cp / max(cp - ch, 1e-7), 0.1, 0.9));
                    float cm = a * (tm - d0) - relief(p0.xy + slide * (tm - d0), L, w);
                    if (cm > 0.0) { tp = tm; cp = cm; } else { t = tm; ch = cm; }
                }
            }
            float2 xy = p0.xy + slide * (t - d0);
            float h0 = a * (t - d0);
            float e = 0.75 * texel;
            float2 g = float2(relief(xy + float2(e, 0.0), L, w) - relief(xy - float2(e, 0.0), L, w),
                              relief(xy + float2(0.0, e), L, w) - relief(xy - float2(0.0, e), L, w)) / (2.0 * e);
            float steep = length(g);
            if (steep > 0.9)
            {
                // a wall crosses the texel grid at an angle: a wider difference, or it shows as hatching
                e = 1.8 * texel;
                g = float2(relief(xy + float2(e, 0.0), L, w) - relief(xy - float2(e, 0.0), L, w),
                           relief(xy + float2(0.0, e), L, w) - relief(xy - float2(0.0, e), L, w)) / (2.0 * e);
            }
            // walls are one texel wide in a height field: keep the normal off the horizon
            g *= min(1.0, 2.2 / max(length(g), 1e-4));
            float3 n = normalize(nb - float3(g, 0.0) + nb * dot(nb.xy, g));
            float4 rho = w > 0.0 ? lerp(colour_at(xy, L), colour_at(xy, L + 1), w) : colour_at(xy, L);
            // sky: highest rise in 8 directions at 4 distances, cosine weighted
            float occ = 0.0;
            float turn = frac(52.9829189 * frac(dot(float2(px), float2(0.06711056, 0.00583715)))) * 0.785398;
            for (int k = 0; k < 8; k++)
            {
                float az = 0.785398 * float(k) + turn;
                float2 dv = float2(cos(az), sin(az));
                float rise = 0.0;
                float r = 2.2 * texel;
                for (int j = 0; j < 4; j++)
                {
                    float2 q = xy + dv * r;
                    rise = max(rise, (height_near(q, level_in(q, L)) - h0) / r);
                    r *= 2.7;
                }
                occ += rise * rise / (1.0 + rise * rise);
            }
            float sky = 1.0 - occ * 0.125;
            // sun: march up to the top of the relief, penumbra from the clearance over distance
            float sun = 1.0;
                        float climb = dot(F.sun.xyz, nb);
            float2 along = F.sun.xy - climb * nb.xy;
            if (climb <= 0.0) sun = 0.0;
            else
            {
                float sl = length(along);
                float s = 1.2 * texel;
                float smax = min((TOP - h0) / climb, 1.2);
                float grow = 1.22;
                for (int i = 0; i < 26 && sun > 0.0; i++)
                {
                    if (s * sl < smax * sl)
                    {
                        float2 q = xy + along * s;
                        float c = h0 + 0.35 * texel * (1.0 + min(steep, 4.0)) + climb * s - height_at(q, level_in(q, L));
                        // the sun's radius is 0.00465; a texel of blur keeps the edge stable
                        float half_ = 0.00465 * s + 0.6 * texel * climb + 0.15 * texel;
                        sun = min(sun, saturate(0.5 + 0.5 * c / half_));
                    }
                    s = max(s * grow, s + 0.9 * texel / max(sl, 0.1));
                }
            }
            surf = float4(to_ecef(n) * max(sky, 0.02), weight);
            mat = float4(rho.rgb, 0.99 * sun + floor(15.0 * rho.w + 0.5)); // two values in one half float
        }
    }
    out_surface.Store(uint2(px), surf);
    out_material.Store(uint2(px), mat);
}
