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

// One 2 m cell of the history (ADR 0182): cell x, y, region seed; then 4 x 4 nodes, one cell
// apart from one cell before it: slope east, north (1/64 mm a texel), stone cover, roundness (x 1024)
struct HistJob { int4 at; int4 node[16]; };
// Where the tuft grid lies: region units of its middle, 1 on; region metres -> its east and north
struct Tufts { int4 at; float4 to; float4 frac_; };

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

[[vk::binding(11, 0)]] StructuredBuffer<HistJob> hist_jobs;
[[vk::binding(12, 0)]] ConstantBuffer<Tufts> tufts_at;
[[vk::binding(13, 0)]] StructuredBuffer<int4> state;
[[vk::binding(14, 0)]] RWStructuredBuffer<int4> state_w;
[[vk::binding(15, 0)]] StructuredBuffer<uint> tufts;     // grass.emergent (grass's contract)
[[vk::binding(16, 0)]] [[vk::image_format("rg32ui")]] WTexture2D<uint2> hist_w;
[[vk::binding(17, 0)]] Texture2D<uint2> hist;            // HIST_CELLS x HIST_CELLS cells, wrapped

static const int HIST_CELLS = 48;
static const int TUFT_N = 384;       // grass::EMERGENT_N, its cell of 0.25 m
static const float TUFT_CELL = 0.25;

// ------------------------------------------------------------------ the history
int4 hist_node(HistJob j, int2 t)    // t: texel of the patch
{
    int2 u = (t - GH_RIM) * 64 + 32 + 4096;
    int2 i = u >> 12, f = u & 4095;
    int k = i.y * 4 + i.x;
    int4 a = (j.node[k] * (4096 - f.x) + j.node[k + 1] * f.x) >> 12;
    int4 b = (j.node[k + 4] * (4096 - f.x) + j.node[k + 5] * f.x) >> 12;
    return (a * (4096 - f.y) + b * f.y) >> 12;
}

[shader("compute")]
[numthreads(8, 8, 1)]
void hist_start(uint3 id : SV_DispatchThreadID)
{
    HistJob j = hist_jobs[id.z];
    int2 t = int2(id.xy);
    int2 p = j.at.xy * 4096 + (t - GH_RIM) * 64 + 32;
    uint seed = uint(j.at.z);
    float stands = 0.0, shelter = 0.0;
    if (tufts_at.at.z == 1)
    {
        float2 m = float2(p - tufts_at.at.xy) * UNIT - tufts_at.frac_.xy;
        float2 g = float2(dot(tufts_at.to.xy, m), dot(tufts_at.to.zw, m)) / TUFT_CELL + float(TUFT_N / 2);
        int2 c0 = int2(floor(g));
        for (int k = 0; k < 25; k++)
        {
            int2 c = c0 + int2(k % 5 - 2, k / 5 - 2);
            uint key = all(c >= 0) && all(c < TUFT_N) ? tufts[c.y * TUFT_N + c.x] : 0u;
            if (key != 0u)
            {
                float2 root = float2(c) + float2(float((key >> 8u) & 255u), float(key & 255u)) / 256.0;
                float d = length(root - g) * TUFT_CELL;
                float r = 0.012 + 0.28 * float((key >> 16u) & 63u) * 0.01;     // stem base, from the crown
                stands = max(stands, saturate(1.5 - d / r));
                shelter = max(shelter, saturate(1.0 - (d - r) / (1.6 * r + 0.09)));
            }
        }
    }
    int4 n = hist_node(j, t);
    float cob = s_cobbles(p, float(n.z) / 1024.0, seed), worn = float(n.w) / 1024.0;
    float cover[2] = { 0.06, 0.10 };
    for (int i = 0; i < 2; i++)
    {
        float c = cover[i] * cob;
        if (c > 0.002)
        {
            SGrain q = s_grains(p, uint(8 - i), seed ^ (0xA001u + uint(i) * 0x101u), c, i == 0 ? 0.42 : 0.50, worn, 0.30, 0.0);
            if (q.id != 0u && q.h > 0.0) { stands = max(stands, 0.9); shelter = max(shelter, 0.5); }
        }
    }
    state_w[(id.z * uint(GH_SIDE) + id.y) * uint(GH_SIDE) + id.x] = gh_start(p, seed, int(round(255.0 * stands)), int(round(255.0 * shelter)));
}

void hist_step(uint3 id, int s)
{
    int2 t = int2(id.xy);
    int base = int(id.z) * GH_SIDE * GH_SIDE;
    int4 a = state[base + t.y * GH_SIDE + t.x];
    int2 slope = hist_node(hist_jobs[id.z], t).xy;
    GhMove sum;
    sum.bed = 0; sum.stone = 0; sum.litter = 0; sum.water = 0; sum.moved = 0;
    for (int k = 0; k < 9; k++)
    {
        if (k != 4)
        {
            int2 o = int2(k % 3 - 1, k / 3 - 1);
            int2 q = clamp(t + o * s, int2(0), int2(GH_SIDE - 1));
            GhMove m = gh_move(a, state[base + q.y * GH_SIDE + q.x], o, s, slope);
            sum.bed += m.bed; sum.stone += m.stone; sum.litter += m.litter; sum.water += m.water; sum.moved += m.moved;
        }
    }
    state_w[base + t.y * GH_SIDE + t.x] = gh_apply(a, sum);
}
[shader("compute")] [numthreads(8, 8, 1)] void hist_step4(uint3 id : SV_DispatchThreadID) { hist_step(id, 4); }
[shader("compute")] [numthreads(8, 8, 1)] void hist_step2(uint3 id : SV_DispatchThreadID) { hist_step(id, 2); }
[shader("compute")] [numthreads(8, 8, 1)] void hist_step1(uint3 id : SV_DispatchThreadID) { hist_step(id, 1); }

[shader("compute")]
[numthreads(8, 8, 1)]
void hist_store(uint3 id : SV_DispatchThreadID)
{
    int2 t = int2(id.xy);
    int2 c = hist_jobs[id.z].at.xy;
    int2 at = ((c % HIST_CELLS) + HIST_CELLS) % HIST_CELLS * GH_CORE + t;
    hist_w.Store(uint2(at), gh_pack(state[(int(id.z) * GH_SIDE + t.y + GH_RIM) * GH_SIDE + t.x + GH_RIM]));
}

// How litter was laid at p: along the edge of its heap (longer the steeper), and how much (1 = mean).
float litter_at(int2 c) { int side = HIST_CELLS * GH_CORE; return float(hist.Load(int3(((c % side) + side) % side, 0)).x >> 24) / 32.0; }
float3 gh_laid(int2 p)
{
    int2 c = p >> int2(6);
    float e = litter_at(c + int2(1, 0)), w = litter_at(c - int2(1, 0)), n = litter_at(c + int2(0, 1)), s = litter_at(c - int2(0, 1));
    float2 g = 0.5 * float2(e - w, n - s);
    float steep = length(g);
    return float3(steep > 1e-4 ? float2(-g.y, g.x) / steep * saturate(2.5 * steep) : float2(0.0), 0.25 * (e + w + n + s));
}

// The history at p, through a quadratic B-spline: its means stay, its texels do not show.
History hist_at(int2 p)
{
    int2 c = p >> int2(6);
    float2 f = (float2(p & int2(63)) + 0.5) / 64.0;
    float2 w[3] = { 0.5 * (1.0 - f) * (1.0 - f), 0.75 - (f - 0.5) * (f - 0.5), 0.5 * f * f };
    History h = gh_none();
    h.stone = 0.0; h.litter = 0.0; h.water = 0.0;
    float moved = 0.0;
    int side = HIST_CELLS * GH_CORE;
    for (int k = 0; k < 9; k++)
    {
        int2 o = int2(k % 3, k / 3);
        int2 q = (((c + o - 1) % side) + side) % side;
        uint2 v = hist.Load(int3(q, 0));
        float ww = w[o.x].x * w[o.y].y;
        float l = float(v.x >> 24) / 32.0;
        h.h += ww * (float(v.x & 0xffffu) - 32768.0) / 64000.0;
        h.stone += ww * float((v.x >> 16) & 255u) / 32.0;
        h.litter += ww * l;
        h.water += ww * float(v.y & 255u) / 40.0;
        moved += ww * float((v.y >> 8) & 255u) * 128.0;
        h.stands += ww * float((v.y >> 16) & 255u) / 255.0;
    }
    h.still = saturate(1.15 - moved / 7000.0);
    h.on = true;
    return h;
}

int2 level_origin(int L) { return int2(L & 1, L >> 1) * SIZE; }

Soil soil_mix(Soil a, Soil b, float w)
{
    Soil s;
    s.dry = lerp(a.dry, b.dry, w); s.tex = lerp(a.tex, b.tex, w);
    s.crust = lerp(a.crust, b.crust, w); s.lith = lerp(a.lith, b.lith, w);
    return s;
}

void bake(uint3 gid, uint3 lid, bool with_history)
{
    Job j = jobs[gid.y];
    int L = j.at.x;
    int2 tx = int2(int(gid.x) & 7, int(gid.x) >> 3) * 8 + int2(lid.xy);
    int2 texel = j.at.yz * TILE + tx;
    float2 w = (float2(tx) + 0.5) / float(TILE);
    Soil s = soil_mix(soil_mix(j.corner[0], j.corner[1], w.x), soil_mix(j.corner[2], j.corner[3], w.x), w.y);
    int2 p = (texel << L) + ((1 << L) >> 1);
    History past = gh_none();
    if (with_history) past = hist_at(p);
    Ground g = soil_eval(p, UNIT * float(1 << L), s, uint(j.at.w), past);
    int2 at = level_origin(L) + (texel & (SIZE - 1));
    height_w.Store(uint2(at), g.h);
    colour_w.Store(uint2(at), sqrt(float4(g.rgb, g.litter)));
}

[shader("compute")]
[numthreads(8, 8, 1)]
void soil_bake(uint3 gid : SV_GroupID, uint3 lid : SV_GroupThreadID) { bake(gid, lid, false); }
[shader("compute")]
[numthreads(8, 8, 1)]
void soil_bake_history(uint3 gid : SV_GroupID, uint3 lid : SV_GroupThreadID) { bake(gid, lid, true); }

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
