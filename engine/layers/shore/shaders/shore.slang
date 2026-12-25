// The water's edge (layers/shore/README.md, ADR 0186). Passes:
//   fs_mark + vs_stone_* / vs_blade (shore.geometry): marks terrain near water, then draws stones,
//     dead stems and sedge into vis.depth and a small G-buffer;
//   fs_ground (shore.ground): gravel, silt and turf edge, the wet band, stones and stems over the
//     resolved terrain, before the lake pass takes its picture of the bed.
// The field textures hold two windows of the CPU's own nodes (src/field.rs). The height above the
// water is the drawn depth minus the drawn level, so the wet band starts at the water line exactly.

#define ATMOSPHERE_SET 1
#include "atmosphere_frame.slang"

struct ShoreFrameU
{
    float4x4 view_proj;
    float4x4 inv_view_proj;
    float4 cam;      // ECEF; w: pre_exposure
    float4 sun;      // direction; w: 1 applies light.sun_vis
    float4 up;       // geodetic up at the camera; w: radius of curvature
    float4 win[2];   // camera in window texels (i, j); z: nodes per m; w: 1 when filled
    float4 di;       // lattice axes: metres to window-0 texels, dot(rel, di) = d(i); w: pixel angle
    float4 dj;       // w: camera height minus the level reference (m)
    float4 ei;       // metres (ECEF axes) per window-0 texel along i; w: time (s)
    float4 ej;
    int4 cell;       // window-0 origin in level-24 cells (mod 2^20)
    float4 item;     // build origin minus camera
    float4 sun_w;    // rgb: exposed weight of the direct sun, as in the surface resolve
    float4 sky_w;    // rgb: of the sky, clouds included
    float4 sky_ratio; // rgb: cloudy over clear sky
};

[[vk::binding(0, 0)]] ConstantBuffer<ShoreFrameU> sf;
[[vk::binding(1, 0)]] Texture2D<float> depth_in;       // terrain.depth, then vis.depth
[[vk::binding(2, 0)]] Texture2DArray<float4> field_a;  // level and ground minus the reference, distance, kind (0 none, 1 lake, 2 creek)
[[vk::binding(3, 0)]] Texture2DArray<float4> field_b;  // bare top, stony, drift line, rock
struct Item { float4 pos; float4 up; uint4 id; };
[[vk::binding(4, 0)]] StructuredBuffer<Item> items;
[[vk::binding(5, 0)]] Texture2D<float4> g_albedo;
[[vk::binding(6, 0)]] Texture2D<float4> g_normal;      // w: code + part
[[vk::binding(7, 0)]] Texture2D<float> g_depth;
[[vk::binding(8, 0)]] Texture2D<float> sun_vis;

static const float C_GROUND = 1.0;
static const float C_STONE = 2.0;
static const float C_BLADE = 3.0;

uint hash2(int2 p, uint s)
{
    uint h = uint(p.x) * 0x8da6b343u ^ uint(p.y) * 0xd8163841u ^ (s + 0x9e3779b9u) * 0xcb1ab31fu;
    h ^= h >> 16; h *= 0x7feb352du; h ^= h >> 15; h *= 0x846ca68bu; h ^= h >> 16;
    return h;
}
float h01(uint a, uint b) { return float(hash2(int2(int(a), int(b)), 77u) >> 8) / 16777216.0; }

struct Field { float level, ground, sd, kind, top, stony, drift, rock; };

bool field_load(float3 rel, out Field f)
{
    f = (Field)0;
    float2 d = float2(dot(rel, sf.di.xyz), dot(rel, sf.dj.xyz));
    [ForceUnroll]
    for (int w = 0; w < 2; w++)
    {
        float2 at = sf.win[w].xy + d * (w == 0 ? 1.0 : 0.25);
        if (f.kind == 0.0 && sf.win[w].w > 0.5 && all(at > 1.0) && all(at < 510.0))
        {
            int2 c = int2(floor(at));
            float2 t = at - float2(c);
            float4 a00 = field_a.Load(int4(c, w, 0)), a10 = field_a.Load(int4(c + int2(1, 0), w, 0));
            float4 a01 = field_a.Load(int4(c + int2(0, 1), w, 0)), a11 = field_a.Load(int4(c + 1, w, 0));
            if (min(min(a00.w, a10.w), min(a01.w, a11.w)) > 0.5)
            {
                float4 a = lerp(lerp(a00, a10, t.x), lerp(a01, a11, t.x), t.y);
                float4 b = lerp(lerp(field_b.Load(int4(c, w, 0)), field_b.Load(int4(c + int2(1, 0), w, 0)), t.x),
                                lerp(field_b.Load(int4(c + int2(0, 1), w, 0)), field_b.Load(int4(c + 1, w, 0)), t.x), t.y);
                f.level = a.x; f.ground = a.y; f.sd = a.z; f.kind = a.w;
                f.top = b.x; f.stony = b.y; f.drift = b.z; f.rock = b.w;
            }
        }
    }
    return f.kind > 0.5;
}

float3 ray_point(float2 px, float2 size, float d)
{
    float4 c = mul(sf.inv_view_proj, float4(px.x / size.x * 2.0 - 1.0, 1.0 - px.y / size.y * 2.0, d, 1.0));
    return c.xyz / c.w;
}
// Height over the level reference, with the curvature of the Earth.
float height(float3 rel)
{
    float u = dot(rel, sf.up.xyz);
    return sf.dj.w + u + max(dot(rel, rel) - u * u, 0.0) / (2.0 * sf.up.w);
}

// ------------------------------------------------------------------ planet-fixed noise
// Cells of 2^-k level-24 cells (0.6 m), x in window-0 texels.

float2 lattice(float3 rel) { return sf.win[0].xy + float2(dot(rel, sf.di.xyz), dot(rel, sf.dj.xyz)); }

float2 dir2(int2 c, uint s)
{
    float a = float(hash2(c, s) >> 8) * (6.2831853 / 16777216.0);
    return float2(cos(a), sin(a));
}
// Gradient noise about -1..1 and its gradient per texel; wavelength 0.6 m / 2^k.
float3 wave(float2 q, int k, uint s)
{
    float f = exp2(float(k));
    float2 x = q * f, i = floor(x), t = x - i;
    int2 c = int2(i) + (k >= 0 ? sf.cell.xy << k : sf.cell.xy >> -k);
    float2 u = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    float2 du = 30.0 * t * t * (t * (t - 2.0) + 1.0);
    float2 ga = dir2(c, s), gb = dir2(c + int2(1, 0), s), gc = dir2(c + int2(0, 1), s), gd = dir2(c + int2(1, 1), s);
    float a = dot(ga, t), b = dot(gb, t - float2(1.0, 0.0)), d = dot(gc, t - float2(0.0, 1.0)), e = dot(gd, t - 1.0);
    float m = a - b - d + e;
    float2 g = ga + (gb - ga) * u.x + (gc - ga) * u.y + (ga - gb - gc + gd) * u.x * u.y + du * (float2(b - a, d - a) + m * u.yx);
    return 1.7 * float3(a + (b - a) * u.x + (d - a) * u.y + m * u.x * u.y, f * g);
}
float3 wave_f(float2 q, int k, uint s, float foot)
{
    float keep = saturate(0.6 / exp2(float(k)) / max(foot, 1e-4) * 0.5 - 1.0);
    return keep > 0.0 ? keep * wave(q, k, s) : 0.0;
}

// Rounded pebbles: height 0..1 and gradient per texel, tone per pebble.
struct Pebble { float h; float2 g; float tone; float hue; };
Pebble pebbles(float2 q, int k, uint s)
{
    float f = exp2(float(k));
    float2 x = q * f, i = floor(x), t = x - i;
    int2 c = int2(i) + (sf.cell.xy << k);
    Pebble o = (Pebble)0;
    [ForceUnroll]
    for (int y = -1; y <= 1; y++)
        [ForceUnroll]
        for (int z = -1; z <= 1; z++)
        {
            uint h = hash2(c + int2(z, y), s);
            float2 p = float2(z, y) + 0.5 + 0.62 * (float2(float(h & 1023u), float((h >> 10) & 1023u)) / 1023.0 - 0.5) - t;
            float r = 0.42 + 0.26 * float((h >> 20) & 255u) / 255.0;
            float an = float(h >> 24) * 0.0245;
            float2 ax = float2(cos(an), sin(an));
            float2 e = float2(dot(p, ax), dot(p, float2(-ax.y, ax.x)) * 1.35) / r;
            float d2 = dot(e, e);
            float hh = d2 < 1.0 ? sqrt(1.0 - d2) * (0.55 + 0.45 * r) : 0.0;
            if (hh > o.h)
            {
                uint h2 = hash2(c + int2(z, y), s + 9u);
                o.h = hh;
                float2 ge = float2(e.x, e.y * 1.35) / r;
                o.g = f * (ge.x * ax + ge.y * float2(-ax.y, ax.x)) / max(sqrt(1.0 - d2), 0.25) * (0.55 + 0.45 * r);
                o.tone = float(h2 & 65535u) / 65535.0;
                o.hue = float(h2 >> 16) / 65535.0;
            }
        }
    return o;
}

// Quartzite and shale of the Cottonwoods: grey, buff, rust, purple grey. Means after the slab
// colours of ecology/shaders/alpine.slang.
float3 stone_colour(float tone, float hue)
{
    float3 c = lerp(float3(0.215, 0.195, 0.178), float3(0.330, 0.268, 0.222), smoothstep(0.15, 0.6, hue));
    c = lerp(c, float3(0.285, 0.165, 0.112), smoothstep(0.72, 0.80, hue));
    c = lerp(c, float3(0.150, 0.132, 0.135), smoothstep(0.88, 0.93, hue));
    return c * (0.92 + 0.95 * tone);
}

// ------------------------------------------------------------------ geometry

struct FsOut { float4 pos : SV_Position; };
[shader("vertex")]
FsOut vs_full(uint v : SV_VulkanVertexID)
{
    FsOut o;
    float2 uv = float2((v << 1) & 2, v & 2);
    o.pos = float4(uv * 2.0 - 1.0, 0.5, 1.0);
    return o;
}

struct GOut
{
    float4 albedo : SV_Target0;
    float4 normal : SV_Target1;
    float depth_copy : SV_Target2;
};

[shader("fragment")]
GOut fs_mark(FsOut i)
{
    GOut o = (GOut)0;
    uint w0, h0;
    depth_in.GetDimensions(w0, h0);
    float d = depth_in.Load(int3(int2(i.pos.xy), 0));
    if (d <= 0.0)
        discard;
    float3 p = ray_point(i.pos.xy, float2(w0, h0), d);
    Field f;
    if (!field_load(p, f))
        discard;
    float h = height(p) - f.level;
    if (h < -4.0 || h > 3.0)
        discard;
    o.normal = float4(sf.up.xyz, C_GROUND);
    o.depth_copy = d;
    return o;
}

struct StoneOut
{
    float4 pos : SV_Position;
    float3 dir : TEXCOORD0;    // direction in the unit stone
    float3 rel : TEXCOORD1;
    nointerpolation uint iid : TEXCOORD2;
};

struct StoneFrame { float3 x, y, z, axes; float3 centre; float p; float show; };

StoneFrame stone_frame(Item it)
{
    StoneFrame s;
    uint seed = it.id.x;
    float r = it.pos.w;
    float a = h01(seed, 11u) * 6.2831853;
    // Slabs lie flat on the ground, with a small tilt.
    float3 up = normalize(it.up.xyz + 0.24 * (h01(seed, 12u) - 0.5) * sf.di.xyz / length(sf.di.xyz) + 0.24 * (h01(seed, 13u) - 0.5) * sf.dj.xyz / length(sf.dj.xyz));
    float3 e = normalize(cross(up, abs(up.z) < 0.9 ? float3(0, 0, 1) : float3(1, 0, 0)));
    float3 n = cross(up, e);
    s.x = cos(a) * e + sin(a) * n;
    s.y = cross(up, s.x);
    s.z = up;
    bool slab = it.id.y >= 3u;
    float flatness = slab ? 0.30 + 0.25 * h01(seed, 14u) : 0.45 + 0.35 * h01(seed, 14u);
    s.axes = r * float3(1.15 + 0.45 * h01(seed, 15u), 0.72 + 0.35 * h01(seed, 16u), flatness);
    if (slab && it.id.z != 0u) s.axes.xy *= 1.45;
    s.p = lerp(7.0, 15.0, h01(seed, 17u) * (slab ? 1.0 : 0.6));
    float3 c = it.pos.xyz + sf.item.xyz;
    float dist = length(c), far = asfloat(it.id.w);
    s.show = (1.0 - smoothstep(0.75, 1.0, dist / far)) * smoothstep(0.5, 1.1, dist / max(r, 0.2));
    // Half to a third buried.
    s.centre = c + up * (s.axes.z * (0.05 + 0.55 * h01(seed, 18u)) * s.show - s.axes.z * (1.0 - s.show));
    s.axes *= max(s.show, 0.001);
    return s;
}

// Smooth intersection of planes: a rounded, faceted stone. Returns the radius along d, and the
// outward gradient in the unit frame.
float stone_radius(uint seed, float pw, float3 d, out float3 grad)
{
    static const float3 B[6] = { float3(1, 0, 0), float3(-1, 0, 0), float3(0, 1, 0), float3(0, -1, 0), float3(0, 0, 1), float3(0, 0, -1) };
    float sum = 0.0;
    grad = 0.0;
    [ForceUnroll]
    for (uint k = 0; k < 11; k++)
    {
        float3 j = float3(h01(seed, 40u + 4u * k), h01(seed, 41u + 4u * k), h01(seed, 42u + 4u * k)) * 2.0 - 1.0;
        float3 n = k < 6 ? normalize(B[k] + 0.38 * j) : normalize(j + float3(0, 0, 0.35));
        float w = k < 6 ? 0.80 + 0.20 * h01(seed, 43u + 4u * k) : 0.88 + 0.22 * h01(seed, 43u + 4u * k);
        float c = max(dot(d, n), 0.0) / w;
        float q = pow(c, pw - 1.0);
        sum += q * c;
        grad += q / w * n;
    }
    return pow(max(sum, 1e-9), -1.0 / pw);
}

StoneOut stone_vertex(uint vid, uint iid, uint U, uint V)
{
    static const uint2 QUAD[6] = { uint2(0, 0), uint2(1, 0), uint2(1, 1), uint2(0, 0), uint2(1, 1), uint2(0, 1) };
    StoneOut o = (StoneOut)0;
    uint q = vid / 6u;
    uint2 c = uint2(q % U, q / U) + QUAD[vid % 6u];
    float a = float(c.x) / float(U) * 6.2831853;
    // The buried part below 35 degrees south is not drawn.
    float t = float(c.y) / float(V) * 2.18;
    float3 d = float3(sin(t) * cos(a), sin(t) * sin(a), cos(t));
    Item it = items[iid];
    StoneFrame s = stone_frame(it);
    float3 g;
    float r = stone_radius(it.id.x, s.p, d, g);
    float3 l = d * r * s.axes;
    float3 p = s.centre + l.x * s.x + l.y * s.y + l.z * s.z;
    o.pos = mul(sf.view_proj, float4(p, 1.0));
    o.dir = d;
    o.rel = p;
    o.iid = iid;
    return o;
}
[shader("vertex")]
StoneOut vs_stone_near(uint v : SV_VulkanVertexID, uint i : SV_VulkanInstanceID) { return stone_vertex(v, i, 22u, 13u); }
[shader("vertex")]
StoneOut vs_stone_far(uint v : SV_VulkanVertexID, uint i : SV_VulkanInstanceID) { return stone_vertex(v, i, 9u, 5u); }

[shader("fragment")]
GOut fs_stone(StoneOut i)
{
    GOut o;
    Item it = items[i.iid];
    StoneFrame s = stone_frame(it);
    uint seed = it.id.x;
    float3 g;
    float3 d = normalize(i.dir);
    stone_radius(seed, s.p, d, g);
    g /= s.axes;
    float3 n = normalize(g.x * s.x + g.y * s.y + g.z * s.z);
    float foot = length(i.rel) * sf.di.w;
    // Grain, pits and beds: noise over the plane that faces the surface most.
    float2 lay = lattice(i.rel);
    float zc = dot(i.rel - s.centre, s.z) * 1.67;
    float3 an = abs(float3(dot(n, s.x), dot(n, s.y), dot(n, s.z)));
    float2 q = an.z > 0.6 ? lay : float2(an.x > an.y ? dot(i.rel - s.centre, s.y) : dot(i.rel - s.centre, s.x), 0.0) * 1.67 + float2(lay.x * 0.05, zc);
    float3 w3 = wave_f(q, 3, 21u + (seed & 7u), foot), w5 = wave_f(q, 5, 22u, foot), w7 = wave_f(q, 7, 23u, foot);
    float bed = wave_f(float2(zc * 1.0 + 0.10 * w3.x, 0.3), 5, seed & 1023u, foot).x;
    n = normalize(n - (0.0060 * w3.y + 0.0026 * w5.y + 0.0011 * w7.y) * s.x - (0.0060 * w3.z + 0.0026 * w5.z + 0.0011 * w7.z) * s.y);
    float3 alb = stone_colour(h01(seed, 31u), h01(seed, 32u));
    // Slabs are the bedrock of the basin: pale buff quartzite, some of it rusted.
    if (it.id.y >= 3u)
        alb = lerp(alb, lerp(float3(0.350, 0.285, 0.245), float3(0.310, 0.190, 0.130), smoothstep(0.6, 0.8, h01(seed, 32u))) * (0.8 + 0.4 * h01(seed, 31u)), 0.8);
    alb *= 1.0 + 0.10 * w3.x + 0.12 * w5.x + 0.22 * w7.x + 0.10 * bed;
    // Rust along cracks, and lichen only well above the wash.
    alb = lerp(alb, float3(0.235, 0.120, 0.065), 0.40 * smoothstep(0.15, 0.6, w3.x + 0.5 * w5.x) * step(0.45, h01(seed, 33u)));
    o.albedo = float4(max(alb, 0.01), 1.0);
    o.normal = float4(n, C_STONE + 0.5);
    o.depth_copy = i.pos.z;
    return o;
}

struct BladeOut
{
    float4 pos : SV_Position;
    float3 normal : NORMAL;
    float3 albedo : COLOR0;
    float part : TEXCOORD0;
};

static const uint BLADES = 11u;
static const uint SEG = 4u;

[shader("vertex")]
BladeOut vs_blade(uint vid : SV_VulkanVertexID, uint iid : SV_VulkanInstanceID)
{
    static const uint2 QUAD[6] = { uint2(0, 0), uint2(1, 0), uint2(1, 1), uint2(0, 0), uint2(1, 1), uint2(0, 1) };
    BladeOut o = (BladeOut)0;
    Item it = items[iid];
    uint leaf = vid / (6u * SEG), seg = (vid / 6u) % SEG;
    uint2 c = QUAD[vid % 6u];
    uint seed = it.id.x;
    float3 base = it.pos.xyz + sf.item.xyz;
    float dist = length(base);
    float show = 1.0 - smoothstep(0.7, 1.0, dist / asfloat(it.id.w));
    if (show <= 0.0)
        return o;
    float3 U = it.up.xyz;
    float3 E = normalize(cross(U, abs(U.z) < 0.9 ? float3(0, 0, 1) : float3(1, 0, 0)));
    float3 N = cross(U, E);
    float r0 = h01(seed, 1u + leaf * 8u), r1 = h01(seed, 2u + leaf * 8u), r2 = h01(seed, 3u + leaf * 8u), r3 = h01(seed, 4u + leaf * 8u);
    float t = float(seg + c.y) / float(SEG), side_u = float(c.x) * 2.0 - 1.0;
    float a0 = h01(seed, 5u) * 6.2831853;
    float3 pos, tang;
    float wide;
    float3 alb;
    float px = dist * sf.di.w;
    if (it.id.y == 8u)
    {
        // A bundle of dead stems, needles and one stick, lying along the old water line.
        float len = it.pos.w * (leaf == 0u ? 1.0 : 0.25 + 0.45 * r0);
        float az = a0 + (leaf == 0u ? 0.0 : 1.5 * (r1 - 0.5));
        float3 dir = cos(az) * E + sin(az) * N;
        float3 across = cross(U, dir);
        float bend = (r2 - 0.5) * 0.5 * len;
        pos = base + dir * (len * (t - 0.5)) + across * (bend * (t - t * t) * 2.0 + (leaf == 0u ? 0.0 : 0.22 * (r3 - 0.5)))
            + U * (0.006 + 0.010 * r0 + (leaf == 0u ? 0.004 : 0.02 * r1 * t));
        tang = dir;
        wide = leaf == 0u ? 0.0035 + 0.013 * it.pos.w * h01(seed, 6u) : 0.0012 + 0.0016 * r2;
        alb = lerp(float3(0.230, 0.195, 0.155), float3(0.105, 0.075, 0.050), r3) * (0.8 + 0.4 * r1);
        o.part = 0.05;
    }
    else
    {
        // Sedge tuft: arching leaves, some of last year's straw.
        float az = a0 + 2.39996 * float(leaf) + 0.6 * r0;
        float3 dir = cos(az) * E + sin(az) * N;
        float len = it.pos.w * (0.6 + 0.6 * r2);
        float lean = 0.10 + 0.40 * r3, droop = 0.5 + 0.9 * r0;
        pos = base + dir * (0.045 * sqrt(r1));
        tang = U;
        float gust = sin(1.7 * sf.ei.w + 6.28 * h01(seed, 7u) + 0.8 * t) * 0.03;
        [loop]
        for (uint k = 0u; k < SEG; k++)
        {
            float a = (float(k) + 0.5) / float(SEG);
            float ang = lean + droop * a * a + gust;
            float3 st = sin(ang) * dir + cos(ang) * U;
            if (k < seg + c.y) { pos += st * (len / float(SEG)); tang = st; }
        }
        wide = 0.0026 * (1.03 - t * t);
        alb = float3(0.092, 0.124, 0.047) * (0.75 + 0.5 * r1);
        alb = r1 > 0.78 ? float3(0.265, 0.190, 0.100) * (0.7 + 0.5 * r3) : lerp(alb, float3(0.19, 0.155, 0.075), 0.5 * smoothstep(0.55, 1.0, t));
        o.part = 0.1 + 0.85 * t;
    }
    float3 eye = normalize(-pos);
    float3 side = normalize(cross(tang, it.id.y == 8u ? eye : lerp(normalize(cross(tang, U) + 1e-4), eye, 0.35)));
    float hw = min(max(wide, 0.40 * px), max(wide * 1.5, 0.9 * px)) * show;
    pos += side * (side_u * hw);
    o.pos = mul(sf.view_proj, float4(pos, 1.0));
    o.normal = normalize(normalize(cross(side, tang)) + 0.5 * side_u * side);
    if (dot(o.normal, eye) < 0.0) o.normal = -o.normal;
    o.albedo = alb;
    return o;
}
[shader("fragment")]
GOut fs_blade(BladeOut i)
{
    GOut o;
    o.albedo = float4(i.albedo, 1.0);
    o.normal = float4(normalize(i.normal), C_BLADE + 0.99 * saturate(i.part));
    o.depth_copy = i.pos.z;
    return o;
}

// ------------------------------------------------------------------ shading

// Short march toward the sun over the drawn depth: stones, stems and tufts throw their shadow
// here, which the terrain's shadow maps do not know. Also the sky they hide.
float2 contact(float3 rel, float3 n, float2 px, float2 size)
{
    float foot = length(rel) * sf.di.w;
    float2 o = 1.0;
    float jit = h01(uint(px.x) & 63u, uint(px.y) & 63u);
    float reach = clamp(60.0 * foot, 0.25, 6.0);
    [ForceUnroll]
    for (int k = 0; k < 12; k++)
    {
        float s = reach * pow((float(k) + 0.3 + 0.7 * jit) / 12.0, 1.7);
        float3 p = rel + n * (1.5 * foot) + sf.sun.xyz * s;
        float4 c = mul(sf.view_proj, float4(p, 1.0));
        float2 uv = c.xy / c.w * float2(0.5, -0.5) + 0.5;
        if (all(uv > 0.0) && all(uv < 1.0))
        {
            float3 q = ray_point(floor(uv * size) + 0.5, size, depth_in.Load(int3(int2(uv * size), 0)));
            float gap = length(p) - length(q);
            if (gap > 0.4 * foot + 0.02 * s && gap < 0.12 + 0.55 * s) o.x = min(o.x, smoothstep(0.75, 1.0, s / reach));
        }
    }
    float3 e = normalize(cross(n, abs(n.z) < 0.9 ? float3(0, 0, 1) : float3(1, 0, 0))), f = cross(n, e);
    float hid = 0.0;
    [ForceUnroll]
    for (int j = 0; j < 8; j++)
    {
        float a = 0.785398 * (float(j) + jit);
        float s = (j & 1) == 0 ? 0.05 : 0.16;
        s = max(s, 4.0 * foot);
        float3 p = rel + (cos(a) * e + sin(a) * f) * s + n * (0.45 * s);
        float4 c = mul(sf.view_proj, float4(p, 1.0));
        float2 uv = c.xy / c.w * float2(0.5, -0.5) + 0.5;
        if (all(uv > 0.0) && all(uv < 1.0))
        {
            float gap = length(p) - length(ray_point(floor(uv * size) + 0.5, size, depth_in.Load(int3(int2(uv * size), 0))));
            hid += gap > 0.0 && gap < 3.0 * s ? 1.0 : 0.0;
        }
    }
    o.y = 1.0 - 0.55 * hid / 8.0;
    return o;
}

[shader("fragment")]
float4 fs_ground(FsOut i) : SV_Target0
{
    uint w0, h0;
    depth_in.GetDimensions(w0, h0);
    float2 size = float2(w0, h0);
    int3 px = int3(int2(i.pos.xy), 0);
    float4 gn = g_normal.Load(px);
    if (gn.w < 0.5)
        discard;
    float d = depth_in.Load(px);
    if (abs(g_depth.Load(px) - d) > 1e-6 * d + 1e-12)
        discard;
    float3 rel = ray_point(i.pos.xy, size, d);
    Field f;
    if (!field_load(rel, f))
        discard;
    float dist = length(rel), foot = dist * sf.di.w;
    float h = height(rel) - f.level;
    float code = floor(gn.w);
    float2 q = lattice(rel);
    float3 v = normalize(-rel);
    float vis = sf.sun.w > 0.5 ? saturate(sun_vis.Load(px)) : 1.0;

    float3 n1 = wave_f(q, 0, 41u, foot), n2 = wave_f(q, 2, 42u, foot), n3 = wave_f(q, 4, 43u, foot), n4 = wave_f(q, 6, 44u, foot);
    float broad = wave_f(q, -3, 45u, foot).x;
    float grain = 0.6 * n1.x + 0.5 * n2.x + 0.4 * n3.x;

    // Damp reaches higher in silt than between stones; swash wets stones a hand above the water.
    float silty = 1.0 - f.stony;
    float reach = lerp(0.060, 0.15, silty) * (1.0 + 0.55 * grain) + 0.02;
    float damp = 1.0 - smoothstep(0.45 * reach, reach + 0.6 * foot, h);

    float3 n = normalize(gn.xyz);
    float3 alb = 0.0;
    float cover = 0.0;
    float rough_film = 0.0;
    if (code < C_STONE)
    {
        // Loose blocks and slabs drawn into the terrain keep their own rock and only get wet.
        float raised = smoothstep(0.10, 0.22, height(rel) - f.ground + 0.02 * foot);
        // Ground slope from the field, over about one node.
        float step_m = max(0.6, 2.0 * foot);
        float3 ei = normalize(sf.ei.xyz), ej = normalize(sf.ej.xyz);
        Field a = f, b = f;
        if (!field_load(rel + ei * step_m, a)) a = f;
        if (!field_load(rel + ej * step_m, b)) b = f;
        float si = (a.ground - f.ground) / step_m, sj = (b.ground - f.ground) / step_m;
        float2 metric = float2(dot(sf.ei.xyz, ei), dot(sf.ej.xyz, ej)); // m per texel

        float edge = f.top * (1.0 + 0.45 * n1.x + 0.35 * n2.x + 0.4 * broad) + 0.03 * n3.x;
        float bare = 1.0 - smoothstep(0.72 * edge, edge + 0.02 + 0.3 * foot, h);
        float2 g = 0.0;
        // Coarse gravel, fine gravel, silt between.
        float stony = saturate(f.stony * 1.15 + 0.45 * n1.x + 0.25 * broad);
        float3 silt = lerp(float3(0.245, 0.200, 0.148), float3(0.175, 0.138, 0.098), silty) * (1.0 + 0.16 * n1.x + 0.14 * n2.x + 0.13 * n3.x + 0.12 * n4.x);
        alb = silt;
        g = 0.020 * n2.yz + 0.006 * n3.yz + 0.0018 * n4.yz;
        float3 mean_gravel = float3(0.270, 0.226, 0.190);
        float k2 = saturate(0.075 / max(foot, 1e-4) * 0.35 - 0.4), k3 = saturate(0.019 / max(foot, 1e-4) * 0.35 - 0.4);
        if (k3 > 0.0)
        {
            Pebble p3 = pebbles(q, 5, 53u);
            float on = smoothstep(0.05, 0.2, p3.h) * smoothstep(0.15, 0.55, stony + 0.25 * n3.x);
            alb = lerp(alb, lerp(mean_gravel, stone_colour(p3.tone, p3.hue) * (0.45 + 0.6 * p3.h), k3), on);
            g = lerp(g, -0.012 * p3.g, on * k3);
        }
        else
            alb = lerp(alb, mean_gravel * (1.0 + 0.2 * n3.x + 0.2 * n2.x), 0.8 * smoothstep(0.15, 0.55, stony));
        if (k2 > 0.0)
        {
            Pebble p2 = pebbles(q, 3, 52u);
            float on = smoothstep(0.08, 0.16, p2.h) * step(1.0 - 0.85 * smoothstep(0.25, 0.95, stony), frac(p2.tone * 7.31));
            float3 c2 = stone_colour(p2.tone, p2.hue) * (0.55 + 0.5 * p2.h) * (1.0 + 0.18 * n4.x + 0.12 * wave_f(q, 8, 46u, foot).x);
            alb = lerp(alb, lerp(mean_gravel, c2, k2), on);
            g = lerp(g, -0.040 * p2.g, on * k2);
        }
        // Drift line: needles and broken stems felted together.
        float dl = (h - f.drift - 0.02 * n1.x - 0.012 * n3.x) / 0.030;
        float drift = exp(-dl * dl) * smoothstep(-0.35, 0.35, n1.x + 0.8 * n2.x + 0.5 * n4.x + 0.3 * broad);
        alb = lerp(alb, float3(0.115, 0.084, 0.055) * (1.0 + 0.5 * n4.x + 0.3 * n3.x), 0.8 * drift);
        // Under water the stones wear a brown film and silt buries them with depth.
        float under = smoothstep(0.0, 0.10, -h);
        alb = lerp(alb, alb * float3(0.92, 0.80, 0.55), 0.7 * under);
        float mud = smoothstep(0.25, 1.1, -h + 0.25 * grain) * lerp(1.0, 0.45, f.stony);
        alb = lerp(alb, float3(0.128, 0.104, 0.066) * (1.0 + 0.15 * n2.x + 0.12 * n3.x), mud);
        g *= 1.0 - 0.8 * mud;

        // g is per texel; to a slope in metres along the two axes.
        float3 grad = (si + g.x / metric.x) * ei + (sj + g.y / metric.y) * ej;
        n = normalize(sf.up.xyz - grad);
        cover = max(bare, drift) * (1.0 - f.rock) * (1.0 - raised);
        cover *= f.kind > 1.5 ? smoothstep(-0.3, 0.1, f.sd) : 1.0;
        rough_film = 1.0 - 0.7 * f.stony;
    }
    else
    {
        alb = g_albedo.Load(px).rgb;
        cover = 1.0;
        rough_film = code < C_BLADE ? 0.6 : 0.0;
        if (code < C_BLADE)
        {
            // Brown film below the line, a pale dried rim above it.
            float under = smoothstep(-0.01, 0.12, -h + 0.03 * grain);
            alb = lerp(alb, alb * float3(0.80, 0.66, 0.40) + float3(0.006, 0.008, 0.0), 0.8 * under);
            float upward = saturate(dot(n, sf.up.xyz));
            alb = lerp(alb, float3(0.122, 0.100, 0.064), under * smoothstep(0.55, 0.95, upward) * smoothstep(0.05, 0.6, -h + 0.2 * grain) * 0.8);
            float rim = smoothstep(reach, reach + 0.03, h) * (1.0 - smoothstep(f.top * 0.8, f.top * 1.2 + 0.05, h + 0.05 * grain));
            alb *= 1.0 + 0.16 * rim;
            // Lichen above the wash.
            float lich = smoothstep(f.top, f.top + 0.2, h) * smoothstep(0.10, 0.45, n3.x + 0.6 * n2.x + 0.3 * n4.x);
            alb = lerp(alb, float3(0.115, 0.112, 0.085), 0.45 * lich);
        }
    }

    float2 con = contact(rel, n, i.pos.xy, size);
    // Wet pores: about half the dry reflectance (Lekner and Dorf 1988), more in blue than red.
    float wet_alb = code >= C_BLADE ? 0.0 : damp;
    float3 sun_l = sf.sun_w.rgb * vis * con.x;
    float hemi = 0.6 + 0.4 * dot(n, sf.up.xyz);
    float ndl = dot(n, sf.sun.xyz);
    float3 a_wet = lerp(alb, alb * float3(0.50, 0.47, 0.43), wet_alb);
    float3 l;
    if (code >= C_BLADE)
    {
        float part = frac(gn.w) / 0.99;
        float3 through = alb * float3(0.30, 0.34, 0.06) * smoothstep(0.08, 0.2, part);
        l = sun_l * (alb * saturate(ndl) + through * saturate(-ndl)) + alb * sf.sky_w.rgb * (con.y * lerp(0.45, 1.0, part));
    }
    else
        l = a_wet * (sun_l * saturate(ndl) + sf.sky_w.rgb * (hemi * con.y));

    // A thin moving film where the wash comes and goes: it mirrors the sky.
    float swash = 0.012 + 0.010 * sin(0.9 * sf.ei.w + 5.0 * n1.x + 3.0 * broad);
    float film = damp * (0.30 + 0.70 * (1.0 - smoothstep(swash, swash + 0.018, h))) * (code < C_BLADE ? 1.0 : 0.0) * smoothstep(-0.004, 0.002, h) * saturate(1.5 - foot / 0.012);
    if (film > 0.0)
    {
        float3 m = normalize(n + rough_film * 1.2 * sf.up.xyz);
        float fr = min(0.02 + 0.98 * pow(1.0 - saturate(dot(m, v)), 5.0), 0.30);
        float3 r = reflect(-v, m);
        r = normalize(r + sf.up.xyz * max(0.03 - dot(r, sf.up.xyz), 0.0));
        float3 hv = normalize(v + sf.sun.xyz);
        float3 sky = sky_radiance(r) * sf.sky_ratio.rgb * sf.cam.w;
        l += film * con.y * (0.75 * fr * sky + sun_l * 0.02 * 20.0 * pow(saturate(dot(m, hv)), 160.0));
        // The water climbs a few millimetres up whatever it touches: a bright thread.
        float men = (1.0 - smoothstep(0.0, max(0.004, 0.7 * foot), h)) * saturate(1.0 - foot / 0.012);
        l += men * 0.10 * sky;
    }
    // The terrain's own colour stays where the bank is not bare; there water only darkens it.
    float dark = code < C_STONE ? damp * smoothstep(-0.01, 0.0, h) * 0.50 : 0.0;
    float alpha = cover + (1.0 - cover) * dark;
    if (alpha < 0.003)
        discard;
    return float4(l * cover, alpha);
}
