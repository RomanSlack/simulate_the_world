// The standing steppe as drawn plants (ADR 0168): the cells of steppe_place.slang's lattices are
// culled and thinned on the GPU, and each plant that stays is a cloud of leaf sprays or blades
// made from the vertex index alone. A plant draws as many elements as its pixels can show, down
// to a handful, so there is one form at every distance and no switch between meshes.
//
// Entry points:
//   cull_cs    materials.plants_cull: tiles of 16 x 16 cells to instances, by size on screen
//   plant_vs, plant_fs  materials.plants: trees_broadleaf.surface units (rgb shade, a = 1 + direct share)

#include "procgen.slang"

struct PlantFrame
{
    float4x4 view_proj;    // camera-relative ECEF -> clip
    float4 planes[4];      // frustum sides, camera-relative, inward unit normals
    uint4 steppe_ij;       // as MatFrame
    float4 steppe_ri;
    float4 steppe_rj;
    float4 steppe_ei;
    float4 steppe_ej;
    float4 steppe_up;
    float4 steppe_sun;
    float4 steppe_sage;
    float4 steppe_sun_w;   // w: radians per pixel
    float4 steppe_sky_w;
    uint4 first[5];        // first instance of each bucket
    uint4 cap[5];
};

struct Inst
{
    float4 foot_h;  // camera-relative foot (m), height
    float rad;
    uint tone_k;    // tone (16 bits), elements drawn (15 bits), top bit: sagebrush
    uint seed;
    uint refl;      // reflectance, square root of rgb in 11, 11 and 10 bits
};

[[vk::binding(0, 0)]] ConstantBuffer<PlantFrame> F;
[[vk::binding(1, 0)]] Texture2DArray<float> ground;
[[vk::binding(2, 0)]] Texture2D<uint4> density;
[[vk::binding(3, 0)]] Texture2D<float4> tint;           // terrain's albedo on 35 m nodes, square root
[[vk::binding(4, 0)]] StructuredBuffer<int4> tiles;     // first cell from the camera's (xy), lattice
[[vk::binding(5, 0)]] RWStructuredBuffer<Inst> insts;
[[vk::binding(6, 0)]] RWStructuredBuffer<uint> args;    // indirect draws, 4 words each

float smooth01(float a, float b, float x)
{
    float t = saturate((x - a) / (b - a));
    return t * t * (3.0 - 2.0 * t);
}

#include "include/steppe_place.slang"

static const uint SHRUB_BUCKETS = 10u; // 16 to 8192 elements
static const uint TUFT_BUCKETS = 10u;  // 8 to 4096
static const float SHRUB_THIN = 0.30;  // footprint (m) from which fewer, larger plants stand for all
static const float TUFT_THIN = 0.06;
static const float TUFT_THIN_M = 450.0; // and from this distance, for long lenses
// The leaves of a bunchgrass reach about this share of the height ADR 0103 gives it (its culms);
// at full height a drawn field hid the sagebrush the march always puts in front.
// plant_depth and tuft_light (steppe_place.slang) are fitted to these numbers: change them together.
static const float2 TUFT_LEAVES = float2(0.62, 0.85);

float3 page_albedo(float2 du)
{
    float2 x = (float2(F.steppe_ij.xy & 16383u) + du) / 16384.0;
    float2 fl = floor(x);
    int2 i = int2(F.steppe_ij.xy >> 14) + int2(fl);
    float2 w = x - fl;
    float3 a = tint.Load(int3(i & 127, 0)).rgb, b = tint.Load(int3((i + int2(1, 0)) & 127, 0)).rgb;
    float3 c = tint.Load(int3((i + int2(0, 1)) & 127, 0)).rgb, d = tint.Load(int3((i + int2(1, 1)) & 127, 0)).rgb;
    float3 s = lerp(lerp(a, b, w.x), lerp(c, d, w.x), w.y);
    return s * s;
}

[shader("compute")]
[numthreads(16, 16, 1)]
void cull_cs(uint3 g : SV_GroupID, uint3 t : SV_GroupThreadID)
{
    int4 tile = tiles[g.x];
    bool shrub = tile.z < 2, turned = (tile.z & 1) != 0;
    uint shift = shrub ? (turned ? 12u : 10u) : (turned ? 10u : 8u);
    Lattice l = lattice_of(turned);
    Plant pl = plant_of(l, tile.xy + int2(t.xy), turned, shrub, shift);
    if (!pl.grows)
        return;
    if (!shrub)
    {
        pl.hm *= TUFT_LEAVES.x;
        pl.rad *= TUFT_LEAVES.y;
    }
    float3 up = F.steppe_up.xyz;
    float3 foot = l.ei * pl.off.x + l.ej * pl.off.y;
    foot += up * (ground_up(foot) - dot(foot, up));
    float dist = length(foot);
    float f = dist * F.steppe_sun_w.w;

    // Thinning by a hashed rank: a plant that stays grows so that all of them cover the same.
    float drawn = (shrub ? shrubs_drawn(f, dist) * smooth01(F.steppe_sage.x, F.steppe_sage.y, dist) : tufts_drawn(f, dist))
        * smooth01(F.steppe_up.w, F.steppe_sun.w, dist);
    float thin = (shrub ? SHRUB_THIN : TUFT_THIN) / max(f, 1e-4);
    if (!shrub)
        thin = min(thin, TUFT_THIN_M / dist);
    float keep = drawn * min(1.0, thin * thin);
    float rank = half01(pcg3d(pl.r).x);
    if (rank >= keep)
        return;
    float band = min(0.2 * keep, 1.0 - keep); // the last to stay shrink away, so none pops
    float s = min((keep - rank) / max(band, 1e-4), 1.0) * sqrt(drawn / max(keep - band * 0.6667, 1e-4));
    float hm = pl.hm * s, rad = pl.rad * s;
    float3 mid = foot + up * (0.5 * hm);
    float reach = max(hm, rad) * 1.2;
    bool seen = true;
    [unroll] for (uint k = 0u; k < 4u; k++)
        seen = seen && dot(F.planes[k].xyz, mid) + F.planes[k].w > -reach;
    if (!seen)
        return;

    float px = hm / max(f, 1e-5);
    // Elements stay a few pixels large until a plant fills about 100: finer ones shimmer in motion.
    float fine = smooth01(30.0, 130.0, px);
    float n = shrub ? clamp(lerp(0.20, 0.55, fine) * px * px, 16.0, 8192.0) : clamp(lerp(0.12, 0.40, fine) * px * px, 8.0, 4096.0);
    uint b = shrub ? uint(clamp(ceil(log2(n / 16.0)), 0.0, float(SHRUB_BUCKETS - 1u)))
                   : SHRUB_BUCKETS + uint(clamp(ceil(log2(n / 8.0)), 0.0, float(TUFT_BUCKETS - 1u)));

    float2 du = lattice_uv(foot);
    uint wet = node_at(tile.xy + int2(t.xy), turned, shift, pl.r).w; // damp, salt: 4 bits each
    float green = DRAWN_GREEN * smooth01(0.35, 0.95, float(wet >> 4u) / 15.0);
    float3 ratio;
    if (shrub)
        ratio = sage_ratio(green, float(wet & 15u) / 15.0, 0.16 * field_at(du, 17u, 0x3601u) + 0.16 * field_at(du, 18u, 0x3602u)
            + 0.14 * field_at(du, 19u, 0x3603u) + 0.10 * field_at(du, 20u, 0x3604u)) * lerp(float3(0.82, 0.87, 0.84), float3(1.10, 1.10, 1.02), pl.tone);
    else
    {
        float patch = field_at(du, 14u, 0x3501u) + 0.8 * field_at(du, 13u, 0x3502u) + 0.7 * field_at(du, 12u, 0x3503u) + 0.6 * field_at(du, 11u, 0x3504u);
        // cured, weathered grey-brown and still green tussocks side by side
        float3 kind = lerp(float3(0.62, 0.70, 0.80), float3(1.08, 1.06, 1.0), smooth01(0.10, 0.45, pl.tone));
        kind = lerp(kind, float3(0.70, 0.98, 0.72), smooth01(0.80, 0.95, pl.tone) * (0.5 + 0.5 * green));
        ratio = straw_ratio(green, patch) * kind;
    }
    uint3 q = uint3(sqrt(saturate(page_albedo(du) * ratio)) * float3(2047.0, 2047.0, 1023.0) + 0.5);

    uint at;
    InterlockedAdd(args[b * 4u + 1u], 1u, at);
    if (at < F.cap[b / 4u][b % 4u])
    {
        Inst o;
        o.foot_h = float4(foot, hm);
        o.rad = rad;
        o.tone_k = uint(pl.tone * 65535.0) | (uint(n + 0.5) << 16u) | (shrub ? 0x80000000u : 0u);
        o.seed = pl.r.y;
        o.refl = q.x | (q.y << 11u) | (q.z << 22u);
        insts[F.first[b / 4u][b % 4u] + at] = o;
    }
    else
        InterlockedAdd(args[b * 4u + 1u], 0xffffffffu);
}

struct VOut
{
    float4 pos : SV_Position;
    float4 shade : SHADE;
};

static const float TAU = 6.2831853;

float3 rnd3(uint a, uint b)
{
    return float3(pcg3d(uint3(a, b, a ^ 0x5bd1e995u)) >> 8u) / 16777216.0;
}

float3 sphere(float2 h, float low)
{
    float z = lerp(low, 1.0, h.x);
    float r = sqrt(max(1.0 - z * z, 0.0));
    return float3(r * cos(TAU * h.y), r * sin(TAU * h.y), z);
}

[shader("vertex")]
VOut plant_vs(uint vid : SV_VulkanVertexID, [[vk::location(0)]] float4 foot_h, [[vk::location(1)]] float rad,
              [[vk::location(2)]] uint tone_k, [[vk::location(3)]] uint seed, [[vk::location(4)]] uint packed)
{
    VOut o;
    uint e = vid / 3u, c = vid % 3u;
    bool shrub = (tone_k >> 31u) != 0u;
    float n = float((tone_k >> 16u) & 0x7fffu);
    float tone = float(tone_k & 0xffffu) / 65535.0;
    float wide = float(seed >> 16u) / 65536.0;
    float hm = foot_h.w;
    float3 refl = float3(float(packed & 2047u) / 2047.0, float((packed >> 11u) & 2047u) / 2047.0, float(packed >> 22u) / 1023.0);
    refl *= refl;
    // plant frame: x, y on the ground along the lattice, z up; metres
    float3 up = F.steppe_up.xyz;
    float3 ex = normalize(F.steppe_ei.xyz - up * dot(F.steppe_ei.xyz, up));
    float3 ey = cross(up, ex);
    float3 sun = float3(dot(F.steppe_sun.xyz, ex), dot(F.steppe_sun.xyz, ey), dot(F.steppe_sun.xyz, up));
    float3 eye = -float3(dot(foot_h.xyz, ex), dot(foot_h.xyz, ey), dot(foot_h.xyz, up));

    // the last fifth of the elements grow in, and all of them together keep the same area
    float band = 0.2 * n;
    float grown = saturate((n - float(e)) / band);
    float area = 1.0 / (n - band * 0.6667); // the plant's leaf area each full element holds
    float3 h1 = rnd3(seed + e, 11u), h2 = rnd3(seed + e, 12u), h3 = rnd3(seed + e, 13u);
    float3 p, nrm;
    float lit, sky, thru;
    if (shrub && e < 18u && n > 150.0)
    {
        // stems from the root to the heads, seen where the leaves are thin
        float an = tone * TAU + 1.0472 * float(e) + h1.x;
        float3 tip = float3(cos(an), sin(an), 0.0) * (rad * lerp(0.25, 0.85, h1.y)) + float3(0.0, 0.0, hm * lerp(0.45, 0.85, h1.z));
        float3 root = float3((h2.xy - 0.5) * 0.18 * rad, -0.03);
        float3 across = normalize(cross(tip - root, eye - root) + 1e-6) * (0.013 * hm * (0.5 + h2.z));
        p = c == 2u ? tip : root + across * (c == 0u ? 1.0 : -1.0);
        nrm = normalize(eye - root);
        refl = float3(0.115, 0.100, 0.082) * (0.7 + 0.6 * h3.x);
        lit = 0.45;
        sky = 0.4;
        thru = 0.0;
    }
    else if (shrub)
    {
        // A sagebrush is a few leafy heads on a spreading base (the forms of steppe.slang's march)
        uint k = h3.z < 0.28 ? 0u : 1u + uint((h3.z - 0.28) / 0.72 * 5.0);
        float v = frac(wide * 7.31 + float(k) * 0.618);
        float an = tone * TAU + 1.2566 * float(k) + 0.5 * v;
        float br = rad * (k == 0u ? 0.60 : lerp(0.34, 0.50, v));
        float top = hm * (k == 0u ? 1.0 : lerp(0.55, 0.96, frac(v * 5.17)));
        float bv = 0.60 * top;
        float3 heart = float3(cos(an), sin(an), 0.0) * (k == 0u ? 0.0 : rad - br) + float3(0.0, 0.0, top - bv);
        float3 u = sphere(h1.xy, -0.45);
        // sprays: narrow at the foot, ragged at the tip, leaning up and outwards
        float cover = lerp(1.5, 2.6, smooth01(8.0, 200.0, n)) * 3.14159 * rad * hm * 0.8;
        float fat = smooth01(300.0, 12.0, n); // few elements are clumps, many are sprays
        float size = min(sqrt(cover * area * 2.0 / lerp(1.0, 1.05, fat)) * grown, 0.9 * hm);
        float slim = smooth01(600.0, 4000.0, n);
        float len = size * lerp(lerp(1.65, 2.30, slim), 1.1, fat), wid = size * lerp(lerp(0.62, 0.445, slim), 0.95, fat);
        float3 axis = normalize(u * float3(0.55, 0.55, 0.35) + float3(0.0, 0.0, 0.62) + (h3 - 0.5) * 0.95);
        float3 at = heart + u * float3(br, br, bv) * lerp(0.60, 1.0, sqrt(h2.x));
        float3 across = normalize(cross(axis, normalize(eye - at) + (h2 - 0.5) * 0.9) + 1e-6);
        p = c == 0u ? at - axis * (0.75 * len)
                    : at + axis * ((c == 1u ? 0.25 : 0.25 - 0.45 * h2.z) * len) + across * (wid * (c == 1u ? 0.5 : -0.5));
        nrm = normalize(u / float3(1.0, 1.0, bv / br) + float3(0.0, 0.0, 0.40) + (h2.yzx - 0.5) * 0.9);
        // sun: the path through the whole crown; leaves in the same patch are lit or shaded together
        float3 rr = float3(1.02 * rad, 1.02 * rad, 0.66 * hm);
        float3 a = (p - float3(0.0, 0.0, 0.38 * hm)) / rr, d = sun / rr;
        float A = dot(d, d), B = dot(a, d), C = min(dot(a, a) - 1.0, 0.0);
        float path = (-B + sqrt(max(B * B - A * C, 0.0))) / A;
        float clear = exp(-1.9 * path / hm * 1.0);
        float3 fk = floor(p / hm * 7.0);
        float fleck = 0.6 * rnd3(uint(int(fk.x) * 73856093 ^ int(fk.y) * 19349663 ^ int(fk.z) * 83492791), seed).x + 0.4 * h3.x;
        lit = lerp(clear, smooth01(-0.2, 0.2, clear - 0.10 - 0.75 * fleck), 0.6 * smooth01(60.0, 1500.0, n));
        float rise = saturate(p.z / hm), inside = saturate(dot(a, a));
        float deep = c == 0u ? 0.55 : 1.0;
        lit *= deep;
        sky = (0.40 + 0.60 * inside) * lerp(0.35, 1.0, smooth01(0.0, 0.7, rise)) * deep;
        refl *= 1.25 * (0.80 + 0.40 * h2.y);
        thru = 0.10;
        if (h2.y > 0.93 && n > 150.0)
        {
            // bare grey twigs stand out of the leaves
            p = c == 0u ? at - axis * (0.5 * len) : at + axis * (0.95 * len) + across * (0.13 * wid * (c == 1u ? 1.0 : -1.0));
            refl = float3(0.200, 0.178, 0.150) * (0.7 + 0.6 * h3.y);
        }
    }
    else
    {
        // a tussock: a sheaf of blades leaning out from its foot, each two triangles that meet at a
        // bend, so blades droop. They differ in length, and some lie over.
        uint side = e & 1u;
        float3 k1 = rnd3(seed + (e >> 1u), 14u), k2 = rnd3(seed + (e >> 1u), 15u);
        float az = TAU * k1.x;
        float3 outw = float3(cos(az), sin(az), 0.0);
        bool lying = k2.z < 0.12;
        float hb = hm * (lying ? 0.35 : lerp(0.45, 1.15, k1.y));
        float reach = rad * (lying ? 1.5 : lerp(0.15, 1.05, k2.x));
        float wid = min(1.7 * 1.15 * rad * hm * area * 4.0 / hb, 0.8 * rad) * grown;
        float3 root = outw * (0.35 * rad * k1.z) - float3(0.0, 0.0, 0.03);
        float3 mid = root + outw * (0.30 * reach) + float3(0.0, 0.0, 0.62 * hb);
        float3 tip = outw * reach + float3(0.0, 0.0, hb * lerp(0.70, 1.0, k2.y));
        float3 across = normalize(cross(tip - root, eye - root) + 1e-6) * (0.5 * wid);
        p = c == 2u ? (side == 0u ? root : tip) : mid + across * (c == 0u ? 1.0 : -1.0);
        nrm = normalize(outw * 0.55 + float3(0.0, 0.0, 0.85));
        float rise = saturate(p.z / hm);
        lit = lerp(0.42, 1.0, rise) * (0.75 + 0.5 * h3.x);
        sky = lerp(0.40, 1.0, rise);
        refl *= 0.93 * (0.82 + 0.36 * h3.y);
        thru = 0.30;
    }
    float nl = dot(nrm, sun);
    float3 direct = F.steppe_sun_w.rgb * refl * (lit * (max(nl, 0.0) + thru * max(-nl, 0.0)) + 0.03);
    float3 amb = F.steppe_sky_w.rgb + F.steppe_sun_w.rgb * bounce_at(max(sun.z, 0.0));
    float3 shade = direct + amb * refl * (sky * (0.7 + 0.3 * nrm.z));
    float3 yy = float3(0.25, 0.6, 0.15);
    // a fifth less than the whole: a cloud that hides the sun lights the plants itself, as grass has it
    o.shade = float4(shade, 1.0 + 0.8 * saturate(dot(direct, yy) / max(dot(shade, yy), 1e-8)));
    float3 w = foot_h.xyz + ex * p.x + ey * p.y + up * p.z;
    o.pos = grown <= 0.0 ? float4(2.0, 2.0, 0.5, 1.0) : mul(F.view_proj, float4(w, 1.0));
    return o;
}

struct FsOut
{
    float4 shade : SV_Target0;
    float2 motion : SV_Target1;
};

[shader("fragment")]
FsOut plant_fs(VOut i)
{
    FsOut o;
    o.shade = i.shade;
    o.motion = i.shade.a * 0.0; // stands still (a constant output lost the device on the 4070)
    return o;
}
