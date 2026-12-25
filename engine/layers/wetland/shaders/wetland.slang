// Wet valley floor (layers/wetland/README.md, ADR 0114). Three passes:
//   fs_cut + vs_near / vs_mid / vs_far (wetland.geometry): banks, bars and basins cut below the
//     terrain along the view ray, then the plants, into vis.depth and a small G-buffer;
//   fs_ground (wetland.ground): mud, banks, still water and plants over the resolved terrain,
//     before the river pass, which draws the running water on the bed cut here;
//   fs_plants (wetland.plants): plants again and the distant stand, over the water.
// Heights below are metres relative to the camera's ellipsoidal height. Plane positions are
// metres from the camera's 256 m tile origin; noise cells add the tile in integers.

#define ATMOSPHERE_SET 1
#include "atmosphere_frame.slang"

struct WetFrame
{
    float4x4 view_proj;
    float4x4 inv_view_proj;
    float4 cam;     // ECEF, pre_exposure
    float4 sun;     // direction, 1 applies light.sun_vis
    float4 up;      // geodetic up at the camera, radius of curvature + height
    float4 east;    // plane axes; w: pixel angle
    float4 north;   // w: time (s)
    float4 axis;    // plane up; w: sin of the sun's elevation
    float4 cam_q;   // camera plane position in its tile, camera height, plant base height offset
    int4 tile;      // camera tile, grid origin
    int4 grid;      // columns, rows, atlas columns, atlas rows
    float4 wind;    // plane m/s, plant origin from the camera's tile
    float4 sun_q;   // horizontal unit direction to the sun (plane), cot of its elevation, 1: skip work that cannot show
    float4 lake;    // Great Salt Lake level at the camera, its slope in the plane, 1 if known
    float4x4 tree_sun;  // camera-relative ECEF to the trees' sun depth maps (ADR 0135), or zero
    float4x4 tree_near;
};

[[vk::binding(0, 0)]] ConstantBuffer<WetFrame> wf;
[[vk::binding(1, 0)]] Texture2D<float> depth_in; // terrain.depth, then vis.depth
[[vk::binding(2, 0)]] StructuredBuffer<uint> slots;
[[vk::binding(3, 0)]] StructuredBuffer<float> bases;
[[vk::binding(4, 0)]] Texture2D<float4> field_a;
[[vk::binding(5, 0)]] Texture2D<float4> field_b;
[[vk::binding(6, 0)]] SamplerState field_lin;
struct Plant { float4 pos; uint4 id; };
[[vk::binding(7, 0)]] StructuredBuffer<Plant> plants;
[[vk::binding(8, 0)]] Texture2D<float4> g_albedo; // rgb reflectance, a blend weight over the terrain
[[vk::binding(9, 0)]] Texture2D<float4> g_normal; // xyz normal, w: code + part
[[vk::binding(10, 0)]] Texture2D<float> g_depth;
[[vk::binding(11, 0)]] Texture2D<float> sun_vis;
[[vk::binding(12, 0)]] Texture2D<float> tree_depth;
[[vk::binding(13, 0)]] Texture2D<float> tree_near;
// Only declared: the far rings are not read here.
[[vk::binding(14, 0)]] Texture2DArray<float4> tree_far;
#define substrate_sampler field_lin
#include "far_shadow_read.slang"
#include "plant_sun.slang"

static const float C_GROUND = 1.0; // part: wetness
static const float C_WATER = 2.0;
static const float C_PLANT = 3.0;  // part: height in the stand / 2.4 m

static const float STAND_M = 2.0;

// STW_WETLAND_FAST=0 does the work whose result is thrown away as well (cost-wetland).
bool fast() { return wf.sun_q.w > 0.5; }

// ------------------------------------------------------------------ plane and field

float3 to_plane(float3 p)
{
    float u = dot(p, wf.up.xyz);
    float h2 = max(dot(p, p) - u * u, 0.0);
    return float3(wf.cam_q.xy + float2(dot(p, wf.east.xyz), dot(p, wf.north.xyz)), u + h2 / (2.0 * wf.up.w));
}

float3 from_plane(float3 q)
{
    float2 d = q.xy - wf.cam_q.xy;
    float3 a = d.x * wf.east.xyz + d.y * wf.north.xyz;
    float k = (q.z - dot(d, d) / (2.0 * wf.up.w) - dot(a, wf.up.xyz)) / dot(wf.axis.xyz, wf.up.xyz);
    return a + k * wf.axis.xyz;
}

struct Wet
{
    float sd, river, run, still;
    float still_h, ground, marsh, meadow;
};

bool field_at(float2 q, out Wet w)
{
    w = (Wet)0;
    float2 t = floor(q / 256.0);
    int2 g = int2(t) + wf.tile.xy - wf.tile.zw;
    if (any(g < 0) || g.x >= wf.grid.x || g.y >= wf.grid.y)
        return false;
    uint s = slots[g.y * wf.grid.x + g.x];
    if (s == 0u)
        return false;
    s -= 1u;
    float2 at = (q - t * 256.0) / 4.0 + 1.0 + 66.0 * float2(s % uint(wf.grid.z), s / uint(wf.grid.z));
    float2 uv = at / (66.0 * float2(wf.grid.zw));
    float4 a = field_a.SampleLevel(field_lin, uv, 0.0);
    float4 b = field_b.SampleLevel(field_lin, uv, 0.0);
    float base = bases[s] - wf.cam_q.z;
    w.sd = a.x; w.river = a.y + base; w.run = a.z; w.still = a.w;
    w.still_h = b.x + base; w.ground = b.y + base; w.marsh = b.z; w.meadow = b.w;
    return true;
}

uint hash2(int2 p, uint s)
{
    uint h = uint(p.x) * 0x8da6b343u ^ uint(p.y) * 0xd8163841u ^ (s + 0x9e3779b9u) * 0xcb1ab31fu;
    h ^= h >> 16; h *= 0x7feb352du; h ^= h >> 15; h *= 0x846ca68bu; h ^= h >> 16;
    return h;
}
float h01(uint a, uint b) { return float(hash2(int2(int(a), int(b)), 77u) >> 8) / 16777216.0; }

// Zero-mean gradient noise in about -1..1 and its gradient (per metre), wavelength 256 / 2^k m.
float2 dir2(int2 c, uint s)
{
    float a = float(hash2(c, s) >> 8) * (6.2831853 / 16777216.0);
    return float2(cos(a), sin(a));
}
float3 wave(float2 q, int k, uint s)
{
    float f = float(1 << k) / 256.0;
    float2 x = q * f;
    float2 i = floor(x);
    float2 t = x - i;
    int2 c = int2(i) + wf.tile.xy * (1 << k);
    float2 u = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    float2 du = 30.0 * t * t * (t * (t - 2.0) + 1.0);
    float2 ga = dir2(c, s), gb = dir2(c + int2(1, 0), s), gc = dir2(c + int2(0, 1), s), gd = dir2(c + int2(1, 1), s);
    float a = dot(ga, t), b = dot(gb, t - float2(1.0, 0.0)), d = dot(gc, t - float2(0.0, 1.0)), e = dot(gd, t - 1.0);
    float m = a - b - d + e;
    float v = a + (b - a) * u.x + (d - a) * u.y + m * u.x * u.y;
    float2 g = ga + (gb - ga) * u.x + (gc - ga) * u.y + (ga - gb - gc + gd) * u.x * u.y + du * (float2(b - a, d - a) + m * u.yx);
    return 1.7 * float3(v, f * g);
}
// The same, faded out below two pixels per wavelength (ADR 0010).
float3 wave_f(float2 q, int k, uint s, float foot)
{
    float keep = saturate(256.0 / float(1 << k) / max(foot, 1e-4) * 0.5 - 1.0);
    return keep > 0.0 ? keep * wave(q, k, s) : 0.0;
}

// ------------------------------------------------------------------ carved ground

float bank_width(Wet w) { return max(w.run, 1.2 * (w.ground - w.river - 2.2)); }
float cut_side(Wet w) { return 1.0 - smoothstep(5.0, 14.0, w.run); }

// Twin of Wet::bank in src/field.rs.
float bank(float run, float width, float rise, float cut, float x)
{
    float soft = x * (0.55 + 0.45 * x);
    float toe = max(0.46 * smoothstep(0.8, 2.4, run), 1.0 - 2.2 / max(rise, 2.2));
    float back = max(1.0 - 0.75 / width, 0.1);
    return lerp(soft, toe * pow(min(x / back, 1.0), 0.7) + (1.0 - toe) * smoothstep(back, 1.0, x), cut);
}

// Clods and turf blocks at the foot of a cut bank: height above the ground they lie on (m).
float fallen(float2 q, float sd, float cut, float run, float foot, out float3 id)
{
    id = 0.0;
    float share = cut * smoothstep(-0.2, 0.5, sd) * (1.0 - smoothstep(run - 1.0, run - 0.2, sd)) * lerp(0.12, 0.50, smoothstep(1.3, 3.0, run));
    if (share <= 0.0 || foot > 0.25)
        return 0.0;
    float top = 0.0;
    [ForceUnroll]
    for (int s = 0; s < 2; s++)
    {
        // Two sizes: turf blocks up to a metre, and clods.
        float cell = s == 0 ? 1.28 : 0.5;
        int per = s == 0 ? 200 : 512; // cells per 256 m tile
        float2 g = q / cell;
        int2 base = int2(floor(g - 0.5));
        [ForceUnroll]
        for (int k = 0; k < 4; k++)
        {
            int2 c = base + int2(k & 1, k >> 1);
            uint h = hash2(c + wf.tile.xy * per, s == 0 ? 101u : 102u);
            bool here = float(h & 255u) / 255.0 <= share;
            float2 mid = float2(c) + 0.5 + 0.35 * (float2(h >> 8 & 255u, h >> 16 & 255u) / 127.5 - 1.0);
            uint h2 = hash2(c + wf.tile.xy * per, s == 0 ? 103u : 104u);
            float a = float(h2 & 255u) * (6.2831853 / 255.0);
            float2 d = (g - mid) * cell;
            d = float2(cos(a) * d.x + sin(a) * d.y, cos(a) * d.y - sin(a) * d.x);
            float2 half_ = cell * lerp(float2(0.16, 0.14), float2(0.44, 0.32), float(h2 >> 8 & 255u) / 255.0);
            float edge = max(abs(d.x) / half_.x, abs(d.y) / half_.y);
            float round = length(d / half_);
            float body = 1.0 - smoothstep(0.30, 1.05, lerp(edge, round, 0.75));
            float tall = half_.y * lerp(0.6, 1.2, float(h2 >> 16 & 255u) / 255.0) * (1.0 + 0.35 * d.x / half_.x);
            if (here && body * tall > top)
            {
                top = body * tall;
                id = float3(float(h2 >> 24) / 255.0, s == 0 ? 1.0 : 0.0, body);
            }
        }
    }
    return top;
}

// How far a cut face stands forward or back: buttresses, slump scars, root wads (m).
float face_lump(float2 q, float foot)
{
    return 0.80 * wave_f(q, 6, 20u, foot).x + 0.42 * wave_f(q, 7, 21u, foot).x + 0.20 * wave_f(q, 9, 22u, foot).x;
}

// Twin of Wet::bed in src/field.rs with lumps along the banks. `ground`: plain height here.
float carve(Wet w, float2 q, float ground, float foot)
{
    float cut = cut_side(w);
    float run = bank_width(w);
    float rise = ground - w.river;
    float river;
    // Slumps, root wads and small gullies.
    // A wave stays within 1.21, so lumps move the bank by less than 1.75 m.
    bool bank = !fast() || (w.sd > -1.0 && w.sd < run + 1.75);
    float lump = 0.0;
    if (bank && (cut > 0.0 || !fast()))
        lump += face_lump(q, foot) * cut;
    if (bank && (cut < 1.0 || !fast()))
        lump += 0.9 * wave_f(q, 5, 23u, foot).x * (1.0 - cut);
    float sd = w.sd + lump * smoothstep(-1.0, 0.5, w.sd);
    if (sd > 0.0)
    {
        river = w.river + rise * bank(w.run, run, w.ground - w.river, cut, min(sd / run, 1.0));
    }
    else
        river = w.river - min(-sd * (0.16 + 0.34 * cut), 1.9);
    float still = w.still > 0.0 ? lerp(w.still_h, ground, smoothstep(0.0, 5.0, w.still))
                                : w.still_h - min(-w.still * 0.09, 0.8);
    float3 id;
    if (cut > 0.0 && w.sd < run && w.sd > -0.2)
        river += fallen(q, w.sd, cut * smoothstep(0.7, 1.4, rise), run, foot, id);
    float z = min(river, still);
    float near = 1.0 - smoothstep(ground - 0.2, ground, z);
    if (near > 0.0 || !fast())
        z += near * (0.035 * wave_f(q, 9, 31u, foot).x + 0.014 * wave_f(q, 11, 32u, foot).x);
    return min(ground, z);
}

// The root mat of the plain hangs over a cut bank as a ragged lip. Distance to it (m, negative
// inside); `under`: the point is under the mat or in front of it, not on top.
static const float TURF_M = 0.15;
float turf(Wet w, float3 at, float ground, float foot, out bool under)
{
    under = false;
    float cut = cut_side(w);
    if (cut < 0.9 || w.sd > bank_width(w) + 1.3 || w.sd < bank_width(w) - 2.4 || foot > 0.12)
        return 1e3;
    float lump = face_lump(at.xy, foot);
    float out_ = 0.42 + 0.30 * wave_f(at.xy, 8, 25u, foot).x + 0.07 * wave_f(at.xy, 11, 26u, foot).x + 0.03 * wave_f(at.xy, 13, 27u, foot).x;
    float ahead = bank_width(w) - max(out_, 0.0) - (w.sd + lump * smoothstep(-1.0, 0.5, w.sd));
    float mid = ground - 0.5 * TURF_M + 0.05 * wave_f(at.xy, 10, 28u, foot).x;
    float side = abs(at.z - mid) - 0.5 * TURF_M;
    under = ahead > side - 0.02 || at.z < mid - 0.3 * TURF_M;
    return max(ahead, side);
}

// Height of a ray point above the cut ground (or the still water in it). `reach`: steepest
// ground expected ahead.
float clearance(float3 at, float off, float foot, out float reach, out float mat)
{
    Wet s;
    reach = 0.5;
    mat = 1e3;
    if (!field_at(at.xy, s))
        return 0.0;
    reach = s.sd < 4.0 && s.sd > -1.5 ? lerp(0.5, 2.8, cut_side(s)) : 0.5;
    float floor_z = carve(s, at.xy, s.ground + off, foot);
    if (s.still < 0.0 && s.sd > 0.5)
        floor_z = max(floor_z, s.still_h);
    bool under;
    mat = turf(s, at, s.ground + off, foot, under);
    return at.z - floor_z;
}

// Over the channel no bank is closer than the waterline, as long as the ray is above water.
float bank_free(float3 at)
{
    Wet s;
    if (!field_at(at.xy, s) || at.z < s.river)
        return 0.0;
    return max(-s.sd - 0.6, 0.0);
}

struct FsOut
{
    float4 pos : SV_Position;
};
[shader("vertex")]
FsOut vs_full(uint v : SV_VulkanVertexID)
{
    FsOut o;
    float2 uv = float2((v << 1) & 2, v & 2);
    o.pos = float4(uv * 2.0 - 1.0, 0.5, 1.0);
    return o;
}

float3 ray_point(float2 px, float2 size, float d)
{
    float4 c = mul(wf.inv_view_proj, float4(px.x / size.x * 2.0 - 1.0, 1.0 - px.y / size.y * 2.0, d, 1.0));
    return c.xyz / c.w;
}

struct GOut
{
    float4 albedo : SV_Target0;
    float4 normal : SV_Target1;
    float depth_copy : SV_Target2;
    float depth : SV_Depth;
};

static const float3 SILT_DRY = float3(0.176, 0.139, 0.098);
static const float3 MUD_WET = float3(0.078, 0.057, 0.037);
static const float3 LITTER = float3(0.150, 0.112, 0.070);

// Margin of the Great Salt Lake by height above its level: brine-wet mud, damp flat, salt
// crust, strand lines, then saltgrass into the terrain's own colour. Terrain depth is kept.
bool shore(float3 q, float foot, inout GOut o)
{
    if (wf.lake.w < 0.5)
        return false;
    float h = q.z - (wf.lake.x + dot(q.xy - wf.cam_q.xy, wf.lake.yz));
    if (h < -0.6 || h > 3.6)
        return false;
    float3 a = wave_f(q.xy, 0, 91u, foot), b = wave_f(q.xy, 2, 92u, foot), c = wave_f(q.xy, 4, 93u, foot);
    float3 e = wave_f(q.xy, 6, 94u, foot), f = wave_f(q.xy, 9, 95u, foot), g = wave_f(q.xy, 13, 96u, foot);
    float x = h + 0.30 * a.x + 0.16 * b.x + 0.07 * c.x + 0.03 * e.x;
    float wet = 1.0 - smoothstep(0.02, 0.42, x);
    float3 alb = lerp(float3(0.265, 0.212, 0.152), float3(0.105, 0.082, 0.054), wet);
    // Crust grows where brine dries out, in rafts with bare mud between.
    float crust = smoothstep(0.18, 0.60, x) * (1.0 - smoothstep(1.2, 2.1, x)) * smoothstep(-0.25, 0.35, 0.8 * b.x + 0.5 * c.x + 0.35 * e.x + 0.25 * f.x);
    alb = lerp(alb, float3(0.440, 0.402, 0.340), 0.85 * crust);
    // Old strand lines: each stand of the lake left a thin ridge of oolite and wrack.
    float line_x = x * 7.0 + 0.5 * e.x;
    float ridge = smoothstep(0.86, 0.99, sin(6.2831853 * line_x) * 0.5 + 0.5) * saturate(0.5 + c.x);
    alb *= 1.0 - 0.28 * ridge * saturate(1.0 - foot / 6.0);
    // Pickleweed and saltgrass come in above the salt.
    float grass = smoothstep(1.0, 2.3, x + 0.5 * c.x + 0.4 * e.x);
    alb = lerp(alb, float3(0.150, 0.135, 0.068) * (1.0 + 0.4 * f.x), 0.8 * grass);
    alb *= 1.0 + 0.10 * a.x + 0.10 * c.x + 0.12 * e.x + 0.10 * f.x + 0.10 * g.x;
    // Desiccation polygons close by.
    float crack = min(abs(wave_f(q.xy, 10, 97u, foot).x), abs(wave_f(q.xy, 10, 98u, foot).x));
    alb *= 1.0 - 0.35 * (1.0 - smoothstep(0.0, 0.05, crack)) * (1.0 - wet) * saturate(1.0 - foot / 0.03);
    float2 s = 0.010 * f.yz + 0.0015 * g.yz + 0.03 * e.yz;
    float weight = (1.0 - smoothstep(2.0, 3.3, x + 0.6 * c.x)) * smoothstep(-0.6, -0.4, h)
        * (1.0 - smoothstep(20000.0, 28000.0, length(q.xy - wf.cam_q.xy)));
    o.albedo = float4(alb, weight);
    o.normal = float4(normalize(wf.axis.xyz - s.x * wf.east.xyz - s.y * wf.north.xyz), C_GROUND + 0.99 * wet);
    return weight > 0.004;
}

[shader("fragment")]
GOut fs_cut(FsOut i)
{
    GOut o = (GOut)0;
    uint w0, h0;
    depth_in.GetDimensions(w0, h0);
    float2 size = float2(w0, h0);
    float d = depth_in.Load(int3(int2(i.pos.xy), 0));
    if (d <= 0.0)
        discard;
    float3 p = ray_point(i.pos.xy, size, d);
    float dist = length(p);
    if (dist > 30000.0)
        discard;
    float3 q = to_plane(p);
    Wet w;
    float foot = dist * wf.east.w;
    if (!field_at(q.xy, w))
    {
        o.depth = o.depth_copy = d;
        if (!shore(q, foot, o))
            discard;
        return o;
    }
    float off = q.z - w.ground;
    float hard = abs(off) > 2.2 && w.sd > 2.0 ? 0.0 : 1.0; // field and terrain disagree: a bluff or a dyke
    float z = carve(w, q.xy, w.ground + off, foot);
    bool wet_here = w.still < 0.0 && w.sd > 0.5;
    if (hard == 0.0 || (z > q.z - 0.015 && w.still > 6.0 && w.sd > 22.0))
    {
        // Untouched terrain: only marked, so the distant stand is laid on it and not on trees.
        o.depth = o.depth_copy = d;
        shore(q, foot, o);
        return o;
    }
    // Follow the ray below the plain to the cut ground or the still water in it.
    float3 dir = p / dist;
    float down = -dot(dir, wf.up.xyz);
    float3 dq = float3(dot(dir, wf.east.xyz), dot(dir, wf.north.xyz), -down);
    float t = 0.0;
    if (foot < 0.35 && down > -0.25)
    {
        float slope = length(dq.xy);
        bool go = true;
        float last = 0.0;
        [loop]
        for (int k = 0; k < 40 && (go || !fast()); k++)
        {
            if (go)
            {
                float3 at = q + dq * t;
                float reach, mat;
                float c = clearance(at, off, foot, reach, mat);
                if (min(c, mat) < 0.004 + 0.0004 * dist)
                    go = false;
                else
                {
                    last = t;
                    t += min(max(clamp(c / max(down + reach * slope, 0.15), 0.02, 9.0), min(bank_free(at) / max(slope, 0.05), 30.0)), max(mat, 0.02));
                }
            }
        }
        // The last step may have gone into the bank: close in on its face.
        float hi = t;
        for (int b = 0; b < 6 && (t > 0.0 || !fast()); b++)
        {
            float mid = 0.5 * (last + hi), reach, mat;
            float c = clearance(q + dq * mid, off, foot, reach, mat);
            if (min(c, mat) < 0.0)
                hi = mid;
            else
                last = mid;
        }
        t = hi;
    }
    float3 at = q + dq * t;
    Wet s = w;
    float g = s.ground + off;
    if (t > 0.0 || !fast())
    {
        if (!field_at(at.xy, s))
            discard;
        g = s.ground + off;
        z = carve(s, at.xy, g, foot);
    }
    float e = max(0.03, 1.2 * foot);
    bool water = s.still < 0.0 && s.sd > 0.5 && s.still_h > z;
    float above = min(s.sd < 25.0 ? z - s.river : 9.0, s.still < 25.0 ? z - s.still_h : 9.0);
    if (foot >= 0.35)
    {
        // Too far to march: the bed just below the water, in this pixel's ray.
        float level = s.sd < 0.0 ? min(q.z, s.river - 0.35) : water ? min(q.z, s.still_h) : q.z;
        at = q + dq * min((q.z - level) / max(down, 0.03), 6.0 * foot + 30.0);
        at.z = level;
    }
    Wet sx = s, sy = s;
    field_at(at.xy + float2(e, 0.0), sx);
    field_at(at.xy + float2(0.0, e), sy);
    float zx = carve(sx, at.xy + float2(e, 0.0), sx.ground + off, foot);
    float zy = carve(sy, at.xy + float2(0.0, e), sy.ground + off, foot);
    float2 grad = float2(zx - z, zy - z) / e;
    bool under;
    bool sod = turf(s, at, g, foot, under) < 0.03 + 2.0 * foot && at.z > z + 0.02;
    if (fast() && !water && !sod && s.sd > 2.1 * bank_width(s) && s.still > 6.2 && max(s.marsh, 0.8 * s.meadow) < 0.066
        && smoothstep(0.55, 1.6, length(grad)) * cut_side(s) <= 0.05)
    {
        // Same bounds as `weight` below, with the noise at its limit: the terrain keeps its colour.
        bool sunk = at.z < q.z - 0.002;
        o.albedo = 0.0;
        o.normal = float4(wf.axis.xyz * (1.0 - 0.5 * smoothstep(0.1, 0.5, length(q - at))), C_GROUND);
        float4 cp = mul(wf.view_proj, float4(sunk ? from_plane(at) : p, 1.0));
        o.depth = sunk ? saturate(cp.z / cp.w) : d;
        o.depth_copy = o.depth;
        return o;
    }

    // Material: wet mud at the waterline, silt above it, strata in the cut bank.
    float3 n1 = wave_f(at.xy, 7, 41u, foot), n2 = wave_f(at.xy, 10, 42u, foot), n3 = wave_f(at.xy, 12, 43u, foot);
    float3 n4 = wave_f(at.xy, 14, 44u, foot);
    float broad = wave_f(at.xy, 4, 45u, foot).x;
    float dry = smoothstep(0.02, 0.34, above + 0.10 * n1.x + 0.05 * n2.x + 0.08 * broad);
    float tone = 1.0 + 0.16 * n1.x + 0.13 * n2.x + 0.12 * n3.x + 0.10 * n4.x + 0.14 * broad;
    float3 alb = lerp(MUD_WET, SILT_DRY, dry * dry) * tone;
    float steep = smoothstep(0.55, 1.6, length(grad)) * cut_side(s);
    if (steep > 0.0)
    {
        float below = g - at.z;
        // Clods and stains in the plane of the face: noise over x and y alone would run down it as stripes.
        float wy = grad.y * grad.y / max(dot(grad, grad), 1e-6);
        float2 fx = float2(at.x, 1.7 * at.z), fy = float2(at.y, 1.7 * at.z);
        wy = smoothstep(0.3, 0.7, wy);
        float c1 = lerp(wave_f(fx, 7, 51u, foot).x, wave_f(fy, 7, 52u, foot).x, wy);
        float c2 = lerp(wave_f(fx, 10, 53u, foot).x, wave_f(fy, 10, 54u, foot).x, wy);
        float c3 = lerp(wave_f(fx, 12, 55u, foot).x, wave_f(fy, 12, 56u, foot).x, wy);
        float bed = wave_f(float2(at.z * 3.1 + 1.4 * c1, s.sd * 0.2), 8, 47u, foot).x * saturate(0.5 + c1);
        tone = lerp(tone, 1.0 + 0.26 * c1 + 0.24 * c2 + 0.20 * c3, steep);
        float3 face = lerp(float3(0.196, 0.150, 0.103), float3(0.140, 0.112, 0.081), 0.5 + 0.5 * bed);
        face = lerp(float3(0.070, 0.050, 0.032), face, smoothstep(0.08, 0.42, below + 0.10 * n2.x));
        // Roots hang out of the face under the turf, longest where the mat is thick.
        float hang = 0.35 + 0.45 * wave_f(at.xy, 7, 57u, foot).x + 0.25 * wave_f(at.xy, 10, 58u, foot).x;
        float strand = smoothstep(0.30, 0.62, wave_f(at.xy, 12, 59u, foot).x + 0.7 * wave_f(at.xy, 14, 60u, foot).x) * saturate(1.0 - foot / 0.03);
        float reach_down = 1.0 - smoothstep(hang * 0.6, max(hang, 0.05), below);
        face = lerp(face, float3(0.150, 0.108, 0.068), 0.8 * strand * reach_down);
        alb = lerp(alb, face * tone * lerp(0.62, 1.0, dry), steep);
    }
    // Fallen turf keeps its grass on top for a season; clods are bare earth.
    float3 piece;
    if (cut_side(s) > 0.0 && fallen(at.xy, s.sd, cut_side(s) * smoothstep(0.7, 1.4, s.ground - s.river), bank_width(s), foot, piece) > 0.05 && piece.y > 0.5 && piece.x < 0.6)
        alb = lerp(alb, lerp(float3(0.120, 0.112, 0.050), LITTER, saturate(0.5 + n3.x + piece.x)) * (1.0 + 0.5 * n4.x), 0.9 * (1.0 - smoothstep(0.5, 1.2, length(grad))) * piece.z);
    // Drift lines of straw and a thin salt bloom where the margin dries out.
    float drift = smoothstep(0.35, 0.75, n1.x + 0.5 * n3.x) * smoothstep(0.10, 0.25, above) * (1.0 - smoothstep(0.35, 0.75, above));
    alb = lerp(alb, LITTER * 1.35, 0.55 * drift);
    float salt = smoothstep(0.15, 0.75, broad + 0.6 * n1.x) * smoothstep(0.20, 0.45, above) * (1.0 - steep) * smoothstep(0.0, 6.0, s.still);
    alb = lerp(alb, float3(0.43, 0.39, 0.33), 0.35 * salt);
    float cover = saturate(max(s.marsh, 0.8 * s.meadow) * 1.5);
    alb = lerp(alb, LITTER * (0.75 + 0.5 * dry) * tone * (1.0 + 0.35 * n4.x), 0.75 * cover);

    float2 rough = (0.020 * n2.yz + 0.0045 * n3.yz + 0.0013 * n4.yz + 0.05 * n1.yz);
    float3 n = normalize(wf.axis.xyz - (grad.x + rough.x) * wf.east.xyz - (grad.y + rough.y) * wf.north.xyz);

    // The terrain keeps its own colour outside the banks and margins.
    float run = bank_width(s);
    float ragged = 1.0 + 0.22 * n1.x + 0.12 * n2.x;
    // Grass comes down the bar in tongues.
    float tongue = 0.5 + 0.5 * wave_f(at.xy, 5, 48u, foot).x;
    float w_river = 1.0 - smoothstep(lerp(0.25 + 0.4 * tongue, 0.8, cut_side(s)), lerp(0.55 + 0.6 * tongue, 1.2, cut_side(s)), s.sd / run * ragged);
    float w_still = 1.0 - smoothstep(0.6, 3.6, s.still * ragged);
    // A bare face never takes the colour of the turf above it.
    float weight = max(max(w_river, w_still), max(0.85 * smoothstep(0.1, 0.6, cover), smoothstep(0.05, 0.4, steep)));
    if (sod)
    {
        // Edge of the root mat: matted dead roots and stems, blades hanging over the rim.
        float strands = wave_f(at.xy, 12, 61u, foot).x + 0.6 * wave_f(at.xy, 14, 62u, foot).x;
        o.albedo = float4(lerp(float3(0.078, 0.058, 0.037), float3(0.122, 0.098, 0.058), smoothstep(-0.8, 1.2, strands + 0.8 * n1.x)) * (1.0 + 0.3 * n4.x + 0.25 * n2.x), under ? 1.0 : 0.0);
        float2 face = float2(sx.sd - s.sd, sy.sd - s.sd);
        face = -face / max(length(face), 1e-4) + 0.35 * float2(n3.x, n4.x);
        o.normal = float4(normalize(0.4 * wf.axis.xyz + face.x * wf.east.xyz + face.y * wf.north.xyz), C_GROUND);
    }
    else if (water)
    {
        o.albedo = float4(0.0, 0.0, 0.0, smoothstep(-0.02, 0.05, s.still_h - z));
        o.normal = float4(wf.axis.xyz, C_WATER + 0.99 * saturate((s.still_h - z) / 0.8));
        o.albedo.rgb = alb;
        o.albedo.a = 1.0;
        at.z = foot < 0.35 ? s.still_h : at.z;
    }
    else
    {
        o.albedo = float4(alb, weight > 0.004 ? weight : 0.0);
        o.normal = float4(n, C_GROUND + 0.99 * (1.0 - dry));
    }
    bool moved = at.z < q.z - 0.002;
    // Length of the stored normal: 1 on the terrain, 0.5 well behind it (load_pixel).
    o.normal.xyz *= 1.0 - 0.5 * smoothstep(0.1, 0.5, length(q - at));
    float4 clip = mul(wf.view_proj, float4(moved ? from_plane(at) : p, 1.0));
    o.depth = moved ? saturate(clip.z / clip.w) : d;
    o.depth_copy = o.depth;
    return o;
}

// ------------------------------------------------------------------ plants

struct PlantOut
{
    float4 pos : SV_Position;
    float3 normal : NORMAL;
    float3 across : TANGENT;
    float3 albedo : COLOR0;
    float3 uv : TEXCOORD0; // across -1..1, along 0..1, height in the stand
    nointerpolation float round : TEXCOORD1;
};

PlantOut blade(uint vid, uint iid, uint BLADES, uint SEG)
{
    PlantOut o = (PlantOut)0;
    Plant pl = plants[iid];
    // Two vertices per row; pass.rs `strip` joins the rows with an index buffer.
    uint leaf = vid / (2u * SEG + 2u);
    uint row = (vid / 2u) % (SEG + 1u);
    uint seed = pl.id.x;
    uint kind = pl.id.y & 15u;
    bool dead = pl.id.y >= 16u;
    float H = pl.pos.w;
    float2 at = pl.pos.xy + wf.wind.zw;
    float3 base = from_plane(float3(at, pl.pos.z + wf.cam_q.w));
    float dist = length(base);
    float full = kind == 2u ? 8.0 : 11.0;
    float keep = min(1.0, pow(full / max(dist, 0.01), 1.5));
    float show = 1.0 - smoothstep(0.80, 1.0, asfloat(pl.id.z) / keep);
    // A walker parts the reeds right in front.
    show *= smoothstep(0.45, 0.95, length(at - wf.cam_q.xy));
    if (show <= 0.0)
        return o; // zero position: degenerate
    float r0 = h01(seed, 1u + leaf * 8u), r1 = h01(seed, 2u + leaf * 8u), r2 = h01(seed, 3u + leaf * 8u), r3 = h01(seed, 4u + leaf * 8u);
    float a0 = h01(seed, 1001u) * 6.2831853;
    float tilt = h01(seed, 1002u), tilt_az = h01(seed, 1003u) * 6.2831853;
    float t = float(row) / float(SEG);
    float u = float(vid & 1u) * 2.0 - 1.0;

    // Blade frame: azimuth, length, lean, droop, half width.
    float az, len, lean, droop, wide, fold = 0.0, fold_t = 1.0;
    float2 foot_xy = 0.0;
    float start = 0.0;
    float round = 0.0;
    float3 alb;
    float bright = 0.80 + 0.40 * h01(seed, 1004u);
    float3 straw = float3(0.265, 0.190, 0.100) * (0.75 + 0.5 * r3);
    if (kind == 0u)
    {
        // Cattail: strap leaves in two opposite ranks, the inner ones tallest.
        float order = float(leaf);
        az = a0 + 3.14159 * float(leaf & 1u) + 0.7 * (r0 - 0.5);
        len = H * (1.02 - 0.055 * order + 0.10 * (r1 - 0.5));
        lean = 0.015 + 0.020 * order * (0.4 + r2);
        droop = 0.06 + 0.45 * r3 * r3 + 0.03 * order;
        wide = lerp(0.0055, 0.0095, h01(seed, 1005u));
        foot_xy = 0.014 * order * float2(cos(az), sin(az));
        alb = float3(0.086, 0.117, 0.061) * (0.82 + 0.36 * r2);
        // Older outer leaves yellow from the tip.
        float old = saturate(0.07 * order - 0.38 + 0.8 * (r1 - 0.4));
        alb = lerp(alb, float3(0.20, 0.165, 0.075), old * smoothstep(0.35, 1.0, t));
        alb = lerp(alb, alb * float3(1.15, 1.1, 1.0), 1.0 - smoothstep(0.0, 0.25, t));
        if (r0 > 0.80 && leaf > 1u) { fold = 1.3 + 1.2 * r1; fold_t = 0.50 + 0.35 * r2; }
        if (dead)
        {
            alb = straw;
            fold = r1 > 0.35 ? 1.4 + 1.3 * r2 : 0.0;
            fold_t = 0.28 + 0.5 * r0;
            lean = 0.06 + 0.5 * r2 * r2;
        }
        bool flower = h01(seed, 1006u) < (dead ? 0.12 : 0.08);
        if (leaf + 1u == BLADES)
        {
            // Stalk with its brown spike and the thin male tip above it.
            if (!flower) return o;
            az = a0; len = H * (dead ? 1.12 : 0.98); lean = 0.03; droop = 0.02; fold = 0.0; fold_t = 1.0;
            foot_xy = 0.0; round = 1.0;
            wide = 0.0034;
            alb = dead ? straw : float3(0.110, 0.130, 0.060);
        }
        if (leaf + 2u == BLADES && BLADES > 5u)
        {
            if (!flower) return o;
            az = a0; len = H * (dead ? 1.12 : 0.98); lean = 0.03; droop = 0.02; fold = 0.0; fold_t = 1.0;
            foot_xy = 0.0; round = 1.0;
            start = 0.83;
            wide = dead ? 0.0135 : 0.0128;
            alb = dead ? float3(0.36, 0.27, 0.165) : float3(0.095, 0.050, 0.025);
        }
    }
    else if (kind == 1u)
    {
        // Hardstem bulrush: a tuft of leafless round stems, brown panicles at the top.
        az = a0 + 2.39996 * float(leaf);
        float rr = 0.05 + 0.13 * sqrt(r0);
        foot_xy = rr * float2(cos(az), sin(az));
        len = H * (0.78 + 0.34 * r1);
        lean = 0.02 + 0.13 * r2;
        droop = 0.03 + 0.10 * r3;
        wide = 0.0042;
        round = 1.0;
        alb = float3(0.062, 0.088, 0.042) * (0.8 + 0.5 * r1);
        alb = lerp(alb, float3(0.140, 0.085, 0.045), smoothstep(0.93, 0.97, t));
        wide *= 1.0 + 1.2 * smoothstep(0.90, 0.96, t);
        if (dead) { alb = straw * 0.9; lean += 0.4 * r3 * r3; }
        else if (r3 > 0.76) alb = straw; // measured stands have more dead stems (FEIS: 59 %), but read as October
    }
    else
    {
        // Sedge tuft: narrow arching leaves.
        az = a0 + 2.39996 * float(leaf) + 0.6 * r0;
        foot_xy = 0.05 * sqrt(r1) * float2(cos(az), sin(az));
        len = H * (0.62 + 0.55 * r2);
        lean = 0.10 + 0.42 * r3;
        droop = 0.5 + 0.9 * r0;
        wide = 0.0024;
        alb = float3(0.092, 0.124, 0.047) * (0.78 + 0.5 * r1);
        if (dead || r1 > 0.80) alb = straw;
        else alb = lerp(alb, float3(0.19, 0.155, 0.075), 0.5 * smoothstep(0.55, 1.0, t));
    }
    alb *= bright;

    // Integrate the bending stem to this segment.
    float3 E = wf.east.xyz, N = wf.north.xyz, U = wf.up.xyz;
    float3 out_dir = cos(az) * E + sin(az) * N;
    float3 lean_all = 0.10 * tilt * tilt * (cos(tilt_az) * E + sin(tilt_az) * N);
    float gust = sin(1.7 * wf.north.w + 0.024543693 * (10.0 * pl.pos.x + 14.0 * pl.pos.y) + 6.28 * tilt);
    float2 blow = wf.wind.xy / max(length(wf.wind.xy), 1.0) * min(length(wf.wind.xy), 8.0) * (0.0045 + 0.0035 * gust);
    float3 sway = blow.x * E + blow.y * N;
    float3 pos = base + foot_xy.x * E + foot_xy.y * N;
    float t0 = start;
    float3 tang = U;
    uint steps = row;
    float range = start > 0.0 ? 0.075 : 1.0;
    if (start > 0.0)
    {
        float ang = lean + droop * start * start * 0.4;
        pos += (sin(ang) * out_dir + cos(ang) * U + start * (lean_all + sway)) * (len * start);
    }
    [loop]
    for (uint k = 0u; k < SEG; k++)
    {
        float a = start + range * (float(k) + 0.5) / float(SEG);
        float ang = lean + droop * a * a + (a > fold_t ? fold : 0.0);
        float3 dir = normalize(sin(ang) * out_dir + cos(ang) * U + lean_all + sway * (2.0 * a));
        if (k < steps)
            pos += dir * (len * range / float(SEG));
        if (k <= max(steps, 1u) - 1u)
            tang = dir;
    }
    float along = start + range * t;
    float3 side = normalize(cross(out_dir, U));
    // Strap leaves twist slowly on their way up.
    float tw = kind == 0u ? (SEG >= 7u ? 2.2 * (0.76 + 0.48 * r2) * len * t : (r2 - 0.5) * 2.6 * t) : 0.0;
    float3 face_dir = normalize(cross(side, tang));
    side = normalize(cos(tw) * side + sin(tw) * face_dir);
    float3 eye = normalize(-pos);
    if (round > 0.0)
        side = normalize(cross(tang, eye));
    float taper = round > 0.0 ? (kind == 1u ? 1.0 - 0.45 * min(t, 0.9) : 1.0) * saturate((1.0 - t) * 14.0) : saturate(kind == 2u ? 1.03 - t * t : 1.03 - t * t * t * t * t);
    if (start > 0.0)
        taper = sqrt(saturate(1.0 - pow(abs(2.0 * t - 1.0), 16.0)));
    // Coarser meshes draw fewer leaves: wider ones keep the stand as dense.
    if (kind == 1u || (kind == 0u && round == 0.0))
        wide *= kind == 1u ? 11.0 / float(BLADES) : 9.0 / float(BLADES > 5u ? BLADES - 2u : BLADES - 1u);
    float hw = wide * taper * show * min(1.0 / keep, 30.0);
    float px = dist * wf.east.w;
    // Keep the drawn blade between half a pixel and one and a half.
    hw = min(max(hw, 0.36 * px * show), max(wide * 1.6, 0.85 * px));
    pos += side * (u * hw);
    o.pos = mul(wf.view_proj, float4(pos, 1.0));
    o.normal = round > 0.0 ? normalize(cross(side, tang)) : normalize(cross(side, tang));
    o.across = side;
    o.albedo = alb;
    o.uv = float3(u, along, saturate(dot(pos - base, U) / 2.4));
    o.round = round;
    return o;
}

[shader("vertex")]
PlantOut vs_near(uint v : SV_VulkanVertexID, uint i : SV_VulkanInstanceID) { return blade(v, i, 11u, 7u); }
[shader("vertex")]
PlantOut vs_mid(uint v : SV_VulkanVertexID, uint i : SV_VulkanInstanceID) { return blade(v, i, 9u, 3u); }
[shader("vertex")]
PlantOut vs_far(uint v : SV_VulkanVertexID, uint i : SV_VulkanInstanceID) { return blade(v, i, 5u, 2u); }
// STW_WETLAND_FAST=0: six vertices per quad, none shared.
uint unshared(uint v, uint SEG)
{
    static const uint QUAD[6] = { 0u, 1u, 3u, 0u, 3u, 2u };
    return v / (6u * SEG) * (2u * SEG + 2u) + 2u * ((v / 6u) % SEG) + QUAD[v % 6u];
}
[shader("vertex")]
PlantOut vs_near0(uint v : SV_VulkanVertexID, uint i : SV_VulkanInstanceID) { return blade(unshared(v, 7u), i, 11u, 7u); }
[shader("vertex")]
PlantOut vs_mid0(uint v : SV_VulkanVertexID, uint i : SV_VulkanInstanceID) { return blade(unshared(v, 3u), i, 9u, 3u); }
[shader("vertex")]
PlantOut vs_far0(uint v : SV_VulkanVertexID, uint i : SV_VulkanInstanceID) { return blade(unshared(v, 2u), i, 5u, 2u); }

struct POut
{
    float4 albedo : SV_Target0;
    float4 normal : SV_Target1;
    float depth_copy : SV_Target2;
};
[shader("fragment")]
POut fs_blade(PlantOut i)
{
    POut o;
    float3 n = normalize(i.normal);
    float u = i.uv.x;
    n = i.round > 0.0 ? normalize(n * sqrt(max(1.0 - u * u, 0.02)) + i.across * u) : normalize(n + 0.55 * u * i.across);
    // Parallel veins and a paler midrib, only where they resolve.
    float vein = 1.0 + (i.round > 0.0 ? 0.0 : 0.10 * cos(u * 17.0) * saturate(1.0 - 4.0 * fwidth(u)));
    o.albedo = float4(i.albedo * vein, 1.0);
    o.normal = float4(n, C_PLANT + 0.99 * i.uv.z);
    o.depth_copy = i.pos.z;
    return o;
}

// ------------------------------------------------------------------ shading

// Direct sun left after the emergent stand up-sun of a point z metres above its foot.
float stand_sun(float2 q, float z)
{
    float left = max(STAND_M - z, 0.0);
    float run = left * min(wf.sun_q.z, 9.0);
    if (run < 0.05)
        return 1.0;
    float sum = 0.0;
    [ForceUnroll]
    for (int k = 0; k < 4; k++)
    {
        Wet s;
        float a = (float(k) + 0.5) / 4.0;
        if (field_at(q + wf.sun_q.xy * run * a, s))
            sum += (s.marsh + 0.25 * s.meadow * step(z + left * a, 0.6)) * 0.25;
    }
    return exp(-1.05 * run * sum);
}

float3 shade_plant(float3 rel, float3 q, float3 alb, float3 n, float part, float vis)
{
    float z = 2.4 * part;
    float3 v = normalize(-rel);
    if (dot(n, v) < 0.0)
        n = -n;
    Wet s;
    field_at(q.xy, s);
    float dens = max(s.marsh, 0.5 * s.meadow);
    float open = stand_sun(q.xy, z) * vis;
    float3 e_sun = sun_radiance(rel);
    float nl = dot(n, wf.sun.xyz);
    // Leaves pass about a fifth of what they reflect (cattail), blue least of all.
    float3 through = alb * float3(0.30, 0.34, 0.06);
    float3 h = normalize(v + wf.sun.xyz);
    float spec = 0.035 * pow(saturate(dot(n, h)), 24.0) * 3.0 * saturate(nl);
    float3 direct = e_sun * open * (alb * saturate(nl) + through * saturate(-nl)) / 3.14159265;
    direct += e_sun * open * spec;
    // Light scattered down between the blades keeps their colour.
    float deep = exp(-1.25 * dens * max(STAND_M - z, 0.0));
    float3 sky = sky_irradiance(normalize(n + 0.6 * wf.up.xyz)) * lerp(0.30, 1.0, deep);
    float3 inter = e_sun * vis * saturate(wf.axis.w) * alb * (0.16 + 0.19 * deep);
    return direct + alb * (sky + inter) / 3.14159265;
}

float3 shade_ground(float3 rel, float3 q, float3 alb, float3 n, float wet, float vis)
{
    Wet s;
    field_at(q.xy, s);
    float dens = max(s.marsh, 0.35 * s.meadow);
    float open = stand_sun(q.xy, 0.0) * vis;
    float3 e_sun = sun_radiance(rel) * open;
    float3 v = normalize(-rel);
    float3 e = e_sun * saturate(dot(n, wf.sun.xyz)) + sky_irradiance(n) * exp(-1.5 * dens);
    // Light thrown back by the sunlit water and bars in front of a bank.
    e += sun_radiance(rel) * saturate(wf.axis.w) * 0.09 * saturate(1.0 - dot(n, wf.up.xyz));
    float3 l = alb / 3.14159265 * e;
    // A water film on fresh mud mirrors the sky.
    // None under the river: there the river pass has its own surface.
    float film = smoothstep(0.84, 1.0, wet) * (s.sd < 6.0 ? smoothstep(-0.03, 0.01, q.z - s.river) : 1.0) * smoothstep(-0.35, 0.45, wave_f(q.xy, 7, 41u, length(rel) * wf.east.w).x + 0.5 * wave_f(q.xy, 4, 45u, length(rel) * wf.east.w).x);
    if (film > 0.0)
    {
        float3 m = normalize(n + 1.5 * wf.up.xyz);
        float f = 0.02 + 0.98 * pow(1.0 - saturate(dot(m, v)), 5.0);
        float3 r = reflect(-v, m);
        r = normalize(r + wf.up.xyz * max(0.03 - dot(r, wf.up.xyz), 0.0));
        float3 hv = normalize(v + wf.sun.xyz);
        l += film * exp(-2.0 * dens) * (f * 0.35 * sky_radiance(r) + e_sun * 0.02 * 3.9 * pow(saturate(dot(m, hv)), 90.0));
    }
    return l;
}

// Mirror ray against the drawn scene. Plants and banks are shaded where it meets them.
float3 mirror(float3 rel, float3 r, float3 sky, float2 size)
{
    float t = 0.15;
    float3 result = sky;
    bool go = true;
    [loop]
    for (int k = 0; k < 40 && (go || !fast()); k++)
    {
        if (go)
        {
            float3 p = rel + r * t;
            float4 c = mul(wf.view_proj, float4(p, 1.0));
            float2 uv = c.xy / c.w * float2(0.5, -0.5) + 0.5;
            if (c.w <= 0.0 || any(uv <= 0.0) || any(uv >= 1.0))
                go = false;
            else
            {
                int2 px = int2(uv * size);
                float d = g_depth.Load(int3(px, 0));
                float4 gn = g_normal.Load(int3(px, 0));
                float ray_d = c.z / c.w;
                if (gn.w >= C_PLANT && d > ray_d)
                {
                    float3 at = ray_point(float2(px) + 0.5, size, d);
                    float gap = length(p) - length(at);
                    if (gap < 0.5 + 0.35 * t)
                    {
                        float4 ga = g_albedo.Load(int3(px, 0));
                        result = shade_plant(at, to_plane(at), ga.rgb, gn.xyz, gn.w - C_PLANT, 1.0);
                        go = false;
                    }
                }
                t += 0.05 + 0.085 * t;
            }
        }
    }
    return result;
}

float3 shade_water(float3 rel, float3 q, float3 bed, float part, float vis, float2 size)
{
    float foot = length(rel) * wf.east.w;
    float3 v = normalize(-rel);
    Wet s;
    field_at(q.xy, s);
    float depth = 0.8 * part;
    // Sheltered water: faint cat's paws only.
    float2 drift = wf.wind.xy * 0.05 * wf.north.w;
    float calm = 1.0 - 0.8 * saturate(s.marsh * 1.5);
    float graze = saturate(dot(v, wf.up.xyz) * 6.0);
    float2 slope = calm * (0.0009 * wave_f(q.xy + drift, 9, 61u, foot / graze).yz + 0.0004 * wave_f(q.xy - 0.7 * drift, 11, 62u, foot / graze).yz);
    slope += 0.012 * wave_f(q.xy + drift, 4, 63u, foot).yz;
    float3 n = normalize(wf.up.xyz - slope.x * wf.east.xyz - slope.y * wf.north.xyz);
    float c = saturate(dot(n, v));
    float f = 0.02 + 0.98 * pow(1.0 - c, 5.0);
    float3 r = reflect(-v, n);
    r = normalize(r + wf.up.xyz * max(0.01 - dot(r, wf.up.xyz), 0.0));
    // Sky seen past the drawn stems still has to come through the stand behind them.
    float2 rh = float2(dot(r, wf.east.xyz), dot(r, wf.north.xyz));
    float past = 0.0, reach = STAND_M / max(dot(r, wf.up.xyz), 0.04);
    [ForceUnroll]
    for (int k0 = 0; k0 < 4; k0++)
    {
        Wet b;
        if (field_at(q.xy + rh * reach * (float(k0) + 0.5) * 0.25, b))
            past += 0.25 * b.marsh;
    }
    float3 reed = float3(0.070, 0.080, 0.036) / 3.14159265 * sky_irradiance(wf.up.xyz) * 0.5;
    float3 sky = mirror(rel, r, lerp(reed, sky_radiance(r), exp(-0.55 * reach * past)), size);
    float open = stand_sun(q.xy, 0.0) * vis;
    float3 e_sun = sun_radiance(rel) * open;
    float3 e = e_sun * saturate(wf.axis.w) + sky_irradiance(wf.up.xyz) * exp(-1.2 * s.marsh);
    // Peat-stained marsh water over dark mud, green with algae.
    float3 k = float3(1.0, 1.2, 2.6);
    float3 tr = exp(-k * depth * (1.0 + 1.0 / max(sqrt(1.0 - (1.0 - c * c) / 1.777), 0.3)));
    float3 body = float3(0.0150, 0.0165, 0.0065) * (1.0 - tr) + 0.52 * bed * 0.6 / 3.14159265 * tr;
    float3 l = f * sky + (1.0 - f) * body * e;
    // Floating duckweed and algae collect along sheltered edges.
    float n1 = wave_f(q.xy, 5, 65u, foot).x, n2 = wave_f(q.xy, 8, 66u, foot).x, n3 = wave_f(q.xy, 11, 67u, foot).x, n4 = wave_f(q.xy, 14, 68u, foot).x;
    float mat = 0.9 * n1 + 0.55 * n2 + 0.35 * n3 + 0.22 * n4 - 0.42 + 0.35 * s.marsh - 0.25 * (1.0 - smoothstep(-14.0, -4.0, s.still));
    float cover = smoothstep(0.0, 0.30, mat) * 0.85;
    float3 weed = float3(0.074, 0.088, 0.030) * (1.0 + 0.3 * n3 + 0.45 * n4);
    l = lerp(l, weed / 3.14159265 * e, cover);
    return l;
}

struct Pixel { float3 rel; float3 q; float4 ga; float4 gn; float drop; bool own; bool same; bool trees; float2 size; int2 px; };

// Sun on ground cut below the terrain. The shadow maps hold the uncut plain, which would
// shade all of it: take the light on the plain around it (clouds, ridges) instead, and the
// bank's own shadow from the field.
float cut_vis(int2 px, float3 rel, float3 q, float2 size)
{
    float lit = 1.0;
    // Heights in the field's own terms: the terrain differs from it by up to a metre or two.
    Wet o;
    float z0 = field_at(q.xy, o) ? max(carve(o, q.xy, o.ground, 0.5), min(q.z, max(o.river, o.still < 0.0 ? o.still_h : o.river))) : q.z;
    [ForceUnroll]
    for (int j = 1; j <= 5; j++)
    {
        float run = 0.5 * float(j * j) * 0.4;
        Wet s;
        if (field_at(q.xy + wf.sun_q.xy * run, s))
            lit = min(lit, smoothstep(-0.15, 0.10, z0 + run / max(wf.sun_q.z, 0.02) - carve(s, q.xy + wf.sun_q.xy * run, s.ground, 0.5)));
    }
    if (fast() && lit <= 0.0)
        return 0.0;
    float scale = 1.0 / (max(length(rel), 1.0) * wf.east.w);
    float sum = 0.0, n = 0.0;
    [ForceUnroll]
    for (int k = 0; k < 16; k++)
    {
        float a = 2.39996 * float(k);
        float m = 5.0 + 3.5 * float(k);
        int2 t = px + int2(float2(cos(a), sin(a) * 0.5) * m * scale);
        bool plain = all(t >= 0) && all(t < int2(size)) && g_normal.Load(int3(t, 0)).w < 0.5
            && g_depth.Load(int3(t, 0)) == depth_in.Load(int3(t, 0));
        sum += plain ? sun_vis.Load(int3(t, 0)) : 0.0;
        n += plain ? 1.0 : 0.0;
    }
    float open = n > 0.0 ? sum / n : 1.0;
    return open * lit;
}

Pixel load_pixel(float2 at)
{
    Pixel o = (Pixel)0;
    uint w0, h0;
    depth_in.GetDimensions(w0, h0);
    o.size = float2(w0, h0);
    int3 px = int3(int2(at), 0);
    float d = depth_in.Load(px);
    if (d <= 0.0)
        discard;
    o.rel = ray_point(at, o.size, d);
    if (length(o.rel) > 30000.0)
        discard;
    o.q = to_plane(o.rel);
    Wet s;
    bool mapped = field_at(o.q.xy, s);
    o.ga = g_albedo.Load(px);
    o.gn = g_normal.Load(px);
    o.same = abs(g_depth.Load(px) - d) <= 1e-6 * d + 1e-12;
    o.own = o.gn.w > 0.5 && o.same;
    if (!mapped && !o.own)
        discard;
    o.px = px.xy;
    float drop = mapped ? smoothstep(0.04, 0.16, s.ground - o.q.z) : 0.0;
    if (o.own && o.gn.w < C_PLANT)
        drop = max(drop, 2.0 - 2.0 * length(o.gn.xyz));
    o.gn.xyz = normalize(o.gn.xyz + float3(0.0, 0.0, 1e-6));
    o.drop = o.own ? saturate(drop) : 0.0;
    o.trees = o.own || (mapped && o.same);
    return o;
}

float pixel_vis(Pixel p)
{
    float vis = 1.0;
    if (wf.sun.w > 0.5)
    {
        vis = saturate(sun_vis.Load(int3(p.px, 0)));
        if (p.drop > 0.0)
            vis = lerp(vis, cut_vis(p.px, p.rel, p.q, p.size), p.drop);
    }
    // Trees and shrubs on the bank shade it, the reeds and the still water.
    float high_cover;
    if (p.trees)
        vis *= plant_sun(p.rel, wf.tree_sun, wf.tree_near, p.gn.w >= C_PLANT, high_cover);
    return vis;
}

// The stand where single plants are no longer drawn: mean cover, lumps and their shading.
float4 canopy(Pixel p)
{
    float3 rel = p.rel, q = p.q;
    bool ground = p.same;
    float dist = length(rel);
    float start = smoothstep(45.0, 170.0, dist);
    float low = smoothstep(18.0, 60.0, dist);
    if (low <= 0.0)
        return 0.0;
    Wet s;
    if (!field_at(q.xy, s))
        return 0.0;
    if (fast() && max(s.marsh * start, s.meadow) <= 0.0)
        return 0.0;
    float foot = dist * wf.east.w;
    // Reeds stand in the water of an old loop too, which lies up to 2.5 m under the plain:
    // without them it is their shade on dark water, a black slot from the air.
    float base = max(carve(s, q.xy, s.ground, foot), min(s.ground, max(s.still < 0.0 ? s.still_h : -1e9, s.sd < 0.0 ? s.river : -1e9)));
    if (base - q.z > 1.0 || (q.z - base > 0.7 && !ground))
        return 0.0;
    float3 v = normalize(-rel);
    float mu = max(dot(v, wf.up.xyz), 0.05);
    float3 a = wave_f(q.xy, 5, 81u, foot), b = wave_f(q.xy, 7, 82u, foot), c = wave_f(q.xy, 8, 83u, foot);
    float3 d = wave_f(q.xy, 10, 84u, foot);
    float lump = 0.4 * wave_f(q.xy, 4, 86u, foot).x + 0.3 * a.x + 0.35 * b.x + 0.35 * c.x + 0.3 * d.x;
    float marsh = saturate(s.marsh * (1.0 + 0.5 * lump));
    float cov_m = (1.0 - exp(-3.2 * marsh / (0.35 + 0.65 * mu))) * start;
    float cov_s = 0.88 * saturate(s.meadow * (1.0 + 0.6 * lump)) * low;
    float cov = max(cov_m, cov_s);
    if (cov <= 0.003)
        return 0.0;
    float tall = cov_m / max(cov_m + cov_s, 1e-4);
    // Last year's straw stands in patches between this year's green.
    float old = saturate(0.30 + 0.55 * a.x + 0.35 * wave_f(q.xy, 3, 85u, foot).x);
    float3 alb = lerp(float3(0.072, 0.089, 0.039), float3(0.132, 0.106, 0.060), old);
    alb = lerp(float3(0.092, 0.098, 0.047) * (1.0 + 0.2 * a.x), alb, tall);
    alb *= 1.2 * (1.0 + 0.55 * lump);
    float2 g = lerp(0.12, 0.42, tall) * (a.yz + 0.7 * b.yz + 0.35 * c.yz + 0.10 * d.yz);
    float3 n = normalize(wf.up.xyz - g.x * wf.east.xyz - g.y * wf.north.xyz);
    float open = lerp(1.0, stand_sun(q.xy, 1.2), 0.6 * tall) * pixel_vis(p);
    float3 e = sun_radiance(rel) * open * saturate(dot(n, wf.sun.xyz)) + sky_irradiance(n);
    return float4(alb / 3.14159265 * e, cov);
}

[shader("fragment")]
float4 fs_ground(FsOut i) : SV_Target0
{
    Pixel p = load_pixel(i.pos.xy);
    if (!p.own || (fast() && p.ga.a <= 0.0))
        discard;
    float vis = pixel_vis(p);
    float code = floor(p.gn.w);
    float part = (p.gn.w - code) / 0.99;
    float3 l;
    if (code >= C_PLANT)
        l = shade_plant(p.rel, p.q, p.ga.rgb, p.gn.xyz, part, vis);
    else if (code >= C_WATER)
        l = shade_water(p.rel, p.q, p.ga.rgb, part, vis, p.size);
    else
        l = shade_ground(p.rel, p.q, p.ga.rgb, p.gn.xyz, part, vis);
    return float4(l * wf.cam.w * p.ga.a, p.ga.a);
}

[shader("fragment")]
float4 fs_plants(FsOut i) : SV_Target0
{
    Pixel p = load_pixel(i.pos.xy);
    if (p.own && p.gn.w >= C_PLANT)
        return float4(shade_plant(p.rel, p.q, p.ga.rgb, p.gn.xyz, (p.gn.w - C_PLANT) / 0.99, pixel_vis(p)) * wf.cam.w, 1.0);
    float4 c = canopy(p);
    if (c.a <= 0.0)
        discard;
    return float4(c.rgb * wf.cam.w * c.a, c.a);
}
