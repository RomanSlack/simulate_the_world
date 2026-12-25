// stw-ground-litter: logs, stumps, branches, cones, stones, burrow mounds, mushrooms, seedlings.
//
//   cull_cs     litter.cull   frustum, distance fade by hash, level of detail; one list per mesh
//   item_vs/fs  litter.draw   the objects, forward-shaded in terrain's convention into
//                             app.surface_ldr, grass.surface and vis.depth (ADR 0101)
//   under_vs/fs litter.draw   the shaded strip of ground along lying wood
//
// Positions are anchor-local metres (east, north, up); camera-relative ECEF = anchor + basis * local.

#include "procgen.slang"

static const uint LODS = 3u;
static const uint CAP[3] = { 512u, 4096u, 16384u };
static const uint CAP_AT[3] = { 0u, 512u, 4608u };
static const uint CAP_ALL = 20992u;
static const uint MESHES = 99u; // then one strip of shaded ground per mesh of lying wood
static const uint WOOD_MESHES = 36u;

struct Frame
{
    float4x4 view_proj;
    float4 anchor;  // xyz anchor minus camera (ECEF, m); w pixels per radian
    float4 basis_e;
    float4 basis_n;
    float4 basis_u;
    float4 sun;     // xyz unit sun (ECEF), w snow depth (m)
    float4 sun_w;   // rgb terrain's direct weight
    float4 sky_w;   // rgb terrain's sky weight
    uint4 count;    // items
};

struct Item
{
    float4 pos;   // start of the axis, length
    float4 axis;  // unit, radius at the start
    float4 rgb;   // reflectance, radius at the end
    uint4 info;   // shape * 3 + variant, hash, decay | bare << 8, reach (m)
};

[[vk::binding(0, 0)]] ConstantBuffer<Frame> F;
[[vk::binding(1, 0)]] StructuredBuffer<Item> items;
[[vk::binding(2, 0)]] RWStructuredBuffer<uint> visible;
[[vk::binding(3, 0)]] RWStructuredBuffer<uint> args; // per mesh: index count, instances, first index, base vertex, first instance
[[vk::binding(0, 1)]] StructuredBuffer<uint> list;

float hashf(uint s) { return float(s >> 8u) * (1.0 / 16777216.0); }
float3 to_ecef(float3 l) { return F.basis_e.xyz * l.x + F.basis_n.xyz * l.y + F.basis_u.xyz * l.z; }

[shader("compute")]
[numthreads(64, 1, 1)]
void cull_cs(uint3 id : SV_DispatchThreadID)
{
    if (id.x >= F.count.x)
        return;
    Item p = items[id.x];
    float3 mid = F.anchor.xyz + to_ecef(p.pos.xyz + p.axis.xyz * (0.5 * p.pos.w));
    float d = length(mid);
    float reach = float(p.info.w);
    if (hashf(p.info.y * 2654435769u) >= 1.0 - smoothstep(0.75 * reach, reach, d))
        return;
    float wide = max(p.axis.w, p.rgb.w);
    float r = 0.5 * p.pos.w + 3.0 * wide;
    // buried: snow covers what is lower than it
    float top = max(p.axis.z * p.pos.w, 0.0) + (abs(p.axis.z) < 0.7 ? 2.0 * wide : 0.0);
    if (top < F.sun.w)
        return;
    float4 c = mul(F.view_proj, float4(mid, 1.0));
    float m = c.w + 2.0 * r;
    if (c.w < -r || abs(c.x) > m || abs(c.y) > m)
        return;
    // size on screen: thickness of wood, height of a plant
    uint shape = p.info.x / 3u;
    float px = (shape < 5u ? 2.0 * wide : max(p.pos.w, 2.0 * wide) * 0.5) * F.anchor.w / max(d, 0.05);
    px *= 0.86 + 0.28 * hashf(p.info.y);
    uint lod = px > 42.0 ? 0u : px > 9.0 ? 1u : 2u;
    uint mesh = p.info.x * LODS + lod;
    uint at;
    InterlockedAdd(args[mesh * 5u + 1u], 1u, at);
    if (at < CAP[lod])
    {
        visible[p.info.x * CAP_ALL + CAP_AT[lod] + at] = id.x;
        if (mesh < WOOD_MESHES)
            InterlockedAdd(args[(MESHES + mesh) * 5u + 1u], 1u);
    }
    else
    {
        uint o;
        InterlockedAdd(args[mesh * 5u + 1u], 0xffffffffu, o);
    }
}

struct VIn
{
    [[vk::location(0)]] float4 pos;
    [[vk::location(1)]] float4 nrm;
    [[vk::location(2)]] float2 uv;
    [[vk::location(3)]] uint mat;
};

struct VOut
{
    float4 pos : SV_Position;
    float3 n : NORMAL;
    float3 rel : REL;
    float3 obj : OBJ;   // metres along the axis, across, up
    float4 uva : UVA;   // uv, height above the start of the axis over size, thinning
    nointerpolation uint2 id : ID; // item, material
};

void frame_of(Item p, out float3 y, out float3 z)
{
    float a = hashf(p.info.y * 747796405u) * 6.2831853;
    float3 ref = abs(p.axis.z) > 0.7 ? float3(cos(a), sin(a), 0.0) : float3(0.0, 0.0, 1.0);
    z = normalize(ref - p.axis.xyz * dot(ref, p.axis.xyz));
    y = cross(z, p.axis.xyz);
}

[shader("vertex")]
VOut item_vs(VIn i, uint inst : SV_VulkanInstanceID)
{
    uint k = list[inst];
    Item p = items[k];
    float3 y, z;
    frame_of(p, y, z);
    float r = lerp(p.axis.w, p.rgb.w, saturate(i.pos.x));
    // wood thinner than 1.2 pixels is drawn that wide and thinned by coverage instead
    float d = length(F.anchor.xyz + to_ecef(p.pos.xyz));
    float least = p.info.x < 12u ? 0.6 * d / F.anchor.w : 0.0;
    float grow = max(least / max(r, 1e-4), 1.0);
    float3 o = float3(i.pos.x * p.pos.w + i.pos.w * r, i.pos.y * r * grow, i.pos.z * r * grow);
    float3 q = p.axis.xyz * o.x + y * o.y + z * o.z;
    float3 n = p.axis.xyz * i.nrm.x + y * i.nrm.y + z * i.nrm.z;
    float3 rel = F.anchor.xyz + to_ecef(p.pos.xyz + q);
    VOut v;
    v.pos = mul(F.view_proj, float4(rel, 1.0));
    v.n = to_ecef(normalize(n));
    v.rel = rel;
    v.obj = o;
    v.uva = float4(i.uv, saturate(i.pos.x), 1.0 / grow);
    v.id = uint2(k, i.mat);
    return v;
}

struct Targets
{
    float4 ldr : SV_Target0;
    float4 surf : SV_Target1;
}

// Value noise on a 3D lattice, 0..1; faded to its mean once a cell is under a pixel.
float noise3(float3 x, uint salt, float foot)
{
    float keep = saturate(1.4 - 1.2 * foot);
    if (keep <= 0.0)
        return 0.5;
    int3 c = int3(floor(x));
    float3 f = x - floor(x);
    f = f * f * (3.0 - 2.0 * f);
    float v = 0.0;
    [unroll] for (uint k = 0u; k < 8u; k++)
    {
        int3 o = int3(int(k & 1u), int((k >> 1u) & 1u), int(k >> 2u));
        float3 w = lerp(1.0 - f, f, float3(o));
        uint3 g = uint3(c + o);
        uint h = (g.x * 0x9e3779b1u ^ g.y * 0x85ebca77u ^ g.z * 0xc2b2ae3du ^ salt) * 0x2c1b3c6du;
        h ^= h >> 15u;
        h *= 0x297a2d39u;
        v += w.x * w.y * w.z * float(h >> 8u) * (1.0 / 16777216.0);
    }
    return lerp(0.5, v, keep);
}

static const uint BARK = 0u, WOOD = 1u, NEEDLES = 2u, LEAF = 3u, CAP_M = 4u, PALE = 5u, SOIL = 6u, HOLE = 7u, STONE = 8u, SCALES = 9u;
static const float3 GREY_WOOD = float3(0.142, 0.105, 0.074); // wood_weathered_grey, measured; bleached pieces up to 1.5x (optics lane)
static const float3 ROT = float3(0.160, 0.085, 0.042);       // brown cubical rot, by eye
static const float3 DEAD_TWIG = float3(0.157, 0.127, 0.098);

[shader("fragment")]
Targets item_fs(VOut i, bool front : SV_IsFrontFace)
{
    Item p = items[i.id.x];
    uint mat = i.id.y;
    uint shape = p.info.x / 3u;
    float decay = float(p.info.z & 255u) / 255.0;
    uint salt = p.info.y;
    float hp = hashf(salt * 747796405u);
    float foot = max(length(ddx(i.rel)), length(ddy(i.rel)));
    float3 o = i.obj + float3(hp * 31.0, 0.0, 0.0);
    float3 up = F.basis_u.xyz;
    float3 n = normalize(i.n);
    float3 view = normalize(-i.rel);
    // Leaves have two sides. On round things a normal can only point away at the outline, where
    // it is interpolated past it: bring it back to the edge.
    float nv = dot(n, view);
    if (nv < 0.0)
        n = mat == NEEDLES || mat == LEAF || mat == PALE ? -n : normalize(n - view * nv);
    float3 R = p.rgb.rgb, T = float3(0.0, 0.0, 0.0);
    float bump = 0.0, deep = 0.0, gloss = 0.02;
    float open = 1.0;

    if (mat == BARK || mat == WOOD)
    {
        bool plant = shape > 8u;
        float big = noise3(o * float3(5.0, 14.0, 14.0), salt, foot * 14.0);
        float furrow = noise3(o * float3(14.0, 95.0, 95.0), salt + 1u, foot * 95.0);
        float fine = noise3(o * float3(60.0, 380.0, 380.0), salt + 2u, foot * 380.0);
        // bark goes first in patches, then altogether: classes 2, 3 and 4 of 5
        // in long strips along the grain, with a torn edge
        float strip = noise3(o * float3(1.6, 11.0, 11.0), salt + 6u, foot * 11.0) + 0.45 * (furrow - 0.5) + 0.25 * (big - 0.5);
        float bare = shape < 5u ? smoothstep(-0.05, 0.05, decay * 1.9 - 0.28 - strip) : 0.0;
        if (mat == WOOD) bare = 1.0;
        float3 bark = p.rgb.rgb * (0.45 + 1.1 * furrow) * (0.85 + 0.3 * fine);
        float crack = smoothstep(0.62, 0.80, noise3(o * float3(3.0, 120.0, 120.0), salt + 3u, foot * 120.0));
        float3 grey = GREY_WOOD * (1.0 + 0.5 * hashf(salt * 2891336453u) * (1.0 - decay));
        float3 wood = lerp(grey, lerp(grey, ROT, 0.8), smoothstep(0.55, 0.85, decay + 0.35 * (big - 0.5)));
        if (mat == WOOD) wood = lerp(wood, float3(0.26, 0.17, 0.09), 0.6 * (1.0 - decay)); // broken ends show fresher wood
        wood *= (0.70 + 0.6 * furrow) * (0.88 + 0.24 * fine) * (1.0 - 0.6 * crack);
        // rotten wood breaks into cubes
        // along cracks across the grain
        float cube = decay > 0.6 ? saturate(1.0 - 9.0 * abs(noise3(o * float3(17.0, 12.0, 12.0), salt + 4u, foot * 17.0) - 0.5)) * smoothstep(0.45, 0.65, noise3(o * 9.0, salt + 7u, foot * 9.0)) * saturate(1.3 - 26.0 * foot) : 0.0;
        wood *= 1.0 - 0.5 * cube;
        R = lerp(bark, wood, bare);
        bump = lerp(0.005 * furrow + 0.002 * fine, 0.002 * furrow - 0.004 * crack - 0.004 * cube, bare);
        if (!plant)
        {
            // litter and moss settle on old wood; moss is about 1% of Wasatch ground (README)
            float lies = saturate(dot(i.n, up)) * smoothstep(0.45, 0.95, decay);
            float duff = smoothstep(0.40, 0.80, 0.6 * noise3(o * float3(4.0, 16.0, 16.0), salt + 5u, foot * 16.0) + 0.4 * fine + 0.45 * lies - 0.30);
            R = lerp(R, float3(0.120, 0.078, 0.047) * (0.6 + 0.8 * fine), duff * step(0.01, lies));
            if (hp > 0.94)
                R = lerp(R, float3(0.062, 0.066, 0.024) * (0.6 + 0.8 * furrow), smoothstep(0.55, 0.70, big + 0.25 * dot(i.n, up) * lies) * step(0.4, decay));
            // under side sees no sky
            open = 0.45 + 0.55 * saturate(0.75 + 0.75 * dot(i.n, up));
        }
        else
            R = DEAD_TWIG * (0.6 + 0.6 * furrow);
        // branch pieces lie half in the duff: browned by it, dark on the under side
        if (shape == 3u)
        {
            R = lerp(R, float3(0.105, 0.070, 0.044) * (0.6 + 0.8 * furrow), 0.35 + 0.5 * hp);
            open *= 0.45 + 0.55 * smoothstep(-0.3, 0.8, dot(i.n, up));
        }
    }
    else if (mat == NEEDLES)
    {
        // a flat spray: needles leave the shoot at an angle, their tips make the ragged edge
        float s = i.uva.y * 24.0 + abs(i.uva.x) * 5.0;
        float fw = fwidth(s);
        float id = floor(s), t = abs(frac(s) - 0.5) * 2.0;
        float len = 0.72 + 0.28 * hashf(uint(int(id) + 64) * 2654435769u ^ salt ^ (i.uva.x > 0.0 ? 0x51u : 0u));
        float keep = saturate(1.3 - fw);
        if (keep > 0.3 && (abs(i.uva.x) > len || (t > 0.80 && abs(i.uva.x) > 0.12)))
            discard;
        float shoot = 1.0 - smoothstep(0.05, 0.12, abs(i.uva.x));
        R *= lerp(1.0, 0.55 + 0.75 * (1.0 - t), keep) * (0.85 + 0.45 * i.uva.y);
        R = lerp(R, float3(0.13, 0.10, 0.06), shoot * keep * 0.8);
        T = R * float3(0.35, 0.45, 0.25);
        open = 0.45 + 0.55 * i.uva.z;
        gloss = 0.03;
    }
    else if (mat == LEAF)
    {
        if ((p.info.z >> 8u) != 0u) // bare in winter
            discard;
        float u = i.uva.x, v = i.uva.y * 2.0 - 1.0;
        if (u * u > (1.0 - v * v) * (1.0 - 0.35 * max(v, 0.0)))
            discard;
        float rib = 1.0 - smoothstep(0.02, 0.09 + fwidth(u), abs(u));
        R *= (0.86 + 0.3 * noise3(float3(u * 3.0, v * 4.0, 0.0), salt, fwidth(v) * 4.0)) * (1.0 + 0.45 * rib);
        T = R * float3(0.95, 1.45, 0.50);
        open = 0.55 + 0.45 * i.uva.z;
        gloss = 0.05;
    }
    else if (mat == CAP_M)
    {
        float spot = noise3(o * 320.0, salt, foot * 320.0);
        R *= (0.75 + 0.5 * spot) * lerp(1.25, 0.8, i.uva.y);
        gloss = 0.05;
    }
    else if (mat == PALE)
    {
        float gill = abs(frac(i.uva.x * 6.0) - 0.5) * 2.0;
        R = float3(0.52, 0.45, 0.34) * lerp(1.0, 0.7 + 0.5 * gill, saturate(1.0 - fwidth(i.uva.x) * 6.0));
        open = 0.6;
    }
    else if (mat == SOIL)
    {
        float clod = noise3(o * 45.0, salt, foot * 45.0), crumb = noise3(o * 170.0, salt + 1u, foot * 170.0);
        R *= (0.55 + 0.65 * clod + 0.35 * crumb) * 0.95;
        bump = 0.010 * clod + 0.004 * crumb;
        gloss = 0.0;
    }
    else if (mat == HOLE)
    {
        R *= 0.5 * (0.7 + 0.6 * noise3(o * 90.0, salt, foot * 90.0));
        open = 0.10;
        gloss = 0.0;
    }
    else if (mat == STONE)
    {
        float grain = noise3(o * 420.0, salt, foot * 420.0), blot = noise3(o * 38.0, salt + 1u, foot * 38.0);
        R *= (0.72 + 0.56 * grain) * (0.80 + 0.40 * blot);
        float lichen = smoothstep(0.60, 0.70, noise3(o * 60.0, salt + 2u, foot * 60.0)) * step(0.45, hp);
        R = lerp(R, float3(0.128, 0.107, 0.072), 0.8 * lichen); // lichen_dark, measured
        R = lerp(R * 0.55, R, smoothstep(0.0, 0.35, i.uva.z)); // soil stain at the ground line
        bump = 0.0012 * grain + 0.003 * blot;
        open = 0.55 + 0.45 * i.uva.z;
    }
    else // SCALES
    {
        // staggered cone scales, pale at the tip, dark between
        float2 c = float2(i.uva.x * 8.0 / 6.2831853, i.uva.y * 13.0);
        c.x += 0.5 * floor(c.y);
        float2 t = frac(c) - float2(0.5, 0.0);
        float edge = saturate(1.0 - length(float2(t.x * 1.7, 1.0 - t.y) * float2(1.0, 0.9)));
        float keep = saturate(1.3 - 1.5 * fwidth(i.uva.y * 13.0));
        R *= lerp(0.95, 0.45 + 1.15 * t.y * smoothstep(0.0, 0.25, edge + 0.15), keep);
        open = 0.6 + 0.4 * saturate(0.5 + dot(i.n, up));
    }

    // relief from the height field `bump` (m)
    float3 dx = ddx(i.rel), dy = ddy(i.rel);
    float3 r1 = cross(dy, n), r2 = cross(n, dx);
    float det = dot(dx, r1);
    float3 g = sign(det) * (ddx(bump) * r1 + ddy(bump) * r2);
    float3 nb = abs(det) * n - g;
    n = dot(nb, nb) > 0.0 ? normalize(lerp(n, normalize(nb), 0.8)) : n;

    float3 L = F.sun.xyz;
    float ndl = dot(n, L);
    float3 direct = max(ndl, 0.0) * R + max(-ndl, 0.0) * T;
    float3 h = normalize(view + L);
    direct += gloss * pow(saturate(dot(n, h)), 14.0) * step(0.0, ndl);
    direct *= smoothstep(0.05, 0.6, open);
    float nu = dot(n, up);
    float3 sky = open * (R * (0.6 + 0.4 * nu) + T * (0.4 - 0.3 * nu));
    float3 ds = F.sun_w.rgb * direct;
    float3 all = ds + F.sky_w.rgb * sky;
    float a = i.uva.w;
    Targets t;
    t.ldr = float4(all, a);
    float share = dot(ds, float3(0.2126, 0.7152, 0.0722)) / max(dot(all, float3(0.2126, 0.7152, 0.0722)), 1e-6);
    t.surf = float4(1.0, share, 0.0, a);
    return t;
}

// ------------------------------------------------------------------ shaded ground beside wood

struct UOut
{
    float4 pos : SV_Position;
    float3 q : Q; // along (0..1), across (-1..1), strength
    float3 rgb : RGB;
};

[shader("vertex")]
UOut under_vs(uint vid : SV_VulkanVertexID, uint inst : SV_VulkanInstanceID)
{
    Item p = items[list[inst]];
    float3 y, z;
    frame_of(p, y, z);
    uint c = vid % 6u;
    float2 q = float2((c == 1u || c == 2u || c == 4u) ? 1.0 : 0.0, (c == 2u || c == 4u || c == 5u) ? 1.0 : -1.0);
    float r = lerp(p.axis.w, p.rgb.w, q.x);
    float reach = min(3.2 * r, r + 0.18);
    float3 l = p.pos.xyz + p.axis.xyz * (p.pos.w * q.x + (2.0 * q.x - 1.0) * 0.5 * r) + y * (q.y * reach) - z * (0.55 * r);
    float3 rel = F.anchor.xyz + to_ecef(l);
    rel *= 1.0 - 0.02 / max(length(rel), 0.5); // clear of the ground's own relief
    UOut o;
    o.pos = mul(F.view_proj, float4(rel, 1.0));
    o.q = float3(q, 0.78);
    // what little light reaches it: dark litter in open shade
    o.rgb = F.sky_w.rgb * float3(0.070, 0.047, 0.029) * 0.45;
    return o;
}

[shader("fragment")]
Targets under_fs(UOut i)
{
    float across = 1.0 - smoothstep(0.30, 1.0, abs(i.q.y));
    float ends = smoothstep(0.0, 0.04, i.q.x) * (1.0 - smoothstep(0.96, 1.0, i.q.x));
    float a = i.q.z * across * ends;
    Targets t;
    t.ldr = float4(i.rgb, a);
    t.surf = float4(1.0, 0.02 * across, 0.0, a);
    return t;
}
