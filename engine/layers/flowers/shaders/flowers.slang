// stw-flowers (flowers-0002): wildflowers near the eye as instanced generated geometry, beyond
// as aggregated drifts from the same planet-fixed fields.
//
//   cull_cs    flowers.cull   frustum, distance fade by hash and level of detail per plant,
//                             appended to one list per mesh
//   plant_vs/fs flowers.draw  the plants, forward-shaded in terrain's convention into
//                             app.surface_ldr, grass.surface and vis.depth (ADR 0101)
//   drift_fs   flowers.drift  ground pixels beyond the plants: Boolean cover of today's
//                             flowers and leaves from the drift fields the placement uses
//
// Positions are anchor-local metres (ENU); camera-relative ECEF = anchor_rel + basis * local.

#include "procgen.slang"
#include "../../plant-motion/shaders/sway.slang"

static const uint SLOTS = 5u;
static const uint MAX_SPECIES = 16u;
static const uint LODS = 4u;
static const uint VARIANTS = 3u;
static const float PI = 3.14159265;
static const uint CAP[4] = { 256u, 2048u, 8192u, 32768u };
static const uint CAP_AT[4] = { 0u, 256u, 2304u, 10496u };
static const uint CAP_ALL = 43264u;

struct Frame
{
    float4x4 view_proj;
    float4x4 inv_view_proj;
    float4 anchor_rel; // xyz anchor minus camera (ECEF, m); w pixels per radian
    float4 basis_e;
    float4 basis_n;
    float4 basis_u;
    float4 sun;        // xyz unit sun (ECEF)
    float4 sun_w;      // rgb terrain's direct weight S
    float4 sky_w;      // rgb terrain's sky weight K
    float4 l2f;        // anchor-local (east, north) metres -> finest units, row-major 2x2
    int4 window;       // bloom window: texels, shift, first dI, first dJ
    uint4 cell0;       // anchor finest i, j; plants; species
    int4 field;        // drift field: first node in i, j of the 4.4 m set and of the 18 m set
    float4 lod;        // plants whole inside x, none beyond y (m); drifts fade z to w (m)
    float4 wind;       // switches: x lean per plant, y drift skips, z tight frustum, w drift field
    float4 wind_field[WIND_ROWS]; // layers/wind
    float4 shelter[18]; // terrain shelter (ADR 0075), as grass and shrubs
};

struct Species
{
    float4 rgbt[SLOTS];
    float4 drift;    // plants per m^2 in a drift, noise threshold, edge half width, form
    float4 flower;   // projected flower area per plant at 10, 35, 80 deg elevation (m^2), stem height
    float4 green;    // same for leaves and stems, salt
    float4 bound;    // sphere around the plant at scale 1: middle height, radius (m)
};

struct Plant
{
    float4 pos;   // xyz root (anchor-local), scale
    float4 pose;  // yaw, lean east, lean north, 0
    uint4 info;   // species, variant, hash, 0
};

[[vk::binding(0, 0)]] ConstantBuffer<Frame> F;
[[vk::binding(1, 0)]] StructuredBuffer<Species> species;
[[vk::binding(2, 0)]] StructuredBuffer<Plant> plants;
[[vk::binding(3, 0)]] RWStructuredBuffer<uint> visible;
[[vk::binding(4, 0)]] RWStructuredBuffer<uint> args; // per mesh: index count, instances, first index, base vertex, first instance
[[vk::binding(5, 0)]] Texture2D<float> depth_tex;
[[vk::binding(6, 0)]] Texture2DArray<float4> bloom_tex;
[[vk::binding(7, 0)]] SamplerState lin;
[[vk::binding(8, 0)]] Texture2D<float4> terrain_normal;
[[vk::binding(9, 0)]] Texture2D<float4> trees_surface; // a > 0 where a broadleaf tree was drawn
[[vk::binding(10, 0)]] RWStructuredBuffer<float4> lean_out; // per plant: lean this frame, last frame
[[vk::binding(11, 0)]] StructuredBuffer<float4> lean_in;
[[vk::binding(12, 0)]] Texture2DArray<float4> field_tex; // drift noise of every species (place.rs Field)
[[vk::binding(13, 0)]] Texture2D<float4> terrain_color; // terrain.color: the ground's measured albedo in terrain's own shade (10 to 12: swarm/fast-flowers)
[[vk::binding(0, 1)]] StructuredBuffer<uint> list;

#define WIND_GRID F.shelter
#include "../../weather/shaders/shelter.slang"
#undef WIND_GRID

float hashf(uint s) { return float(s >> 8u) * (1.0 / 16777216.0); }
float3 to_ecef(float3 l) { return F.basis_e.xyz * l.x + F.basis_n.xyz * l.y + F.basis_u.xyz * l.z; }
float3 to_local(float3 v) { return float3(dot(v, F.basis_e.xyz), dot(v, F.basis_n.xyz), dot(v, F.basis_u.xyz)); }
float explicit_weight(float d) { return 1.0 - smoothstep(F.lod.x, F.lod.y, d); }

// A petal gives back at most 95% of the light it gets (reflected plus transmitted).
float3 spare_light(float3 all) { return min(0.95 / max(all, 0.95), 1.0); }

// grass.surface g: the sun's part of a shade as the app's resolve expects it (sun_share in
// app.slang), for a grey surface under this sun and sky. A luminance share of the coloured shade
// left too much red in shadow. `direct` and `sky` are the shade's two parts before the light's
// colour, weighted by the pigment.
float sun_part(float3 direct, float3 sky)
{
    const float3 luma = float3(0.2126, 0.7152, 0.0722);
    float3 w = direct + sky;
    float a = dot(direct, w) * dot(F.sun_w.rgb, luma);
    return a / max(a + dot(sky, w) * dot(F.sky_w.rgb, luma), 1e-9);
}

// How far a plant leans in the wind (east, north), this frame and the last: layers/wind at the
// root, with a springy tremble as the blades.
float4 plant_lean(Plant p)
{
    float3 root = F.anchor_rel.xyz + to_ecef(p.pos.xyz);
    float rnd = hashf(p.info.z);
    float calm = wind_fraction(root);
    float2 lean[2];
    [unroll] for (uint f = 0u; f < 2u; f++)
    {
        float2 air = wind_velocity(F.wind_field, root, f, 0.12) * calm;
        float speed = length(air);
        lean[f] = p.pose.yz + air * (0.6 / (7.0 + speed) + 0.075 / (3.0 + speed) * wind_beat(F.wind_field, f, 0.8 + 0.7 * rnd, 7.0 * rnd).x);
    }
    return float4(lean[0], lean[1]);
}

// ------------------------------------------------------------------ flowers.cull

[shader("compute")]
[numthreads(64, 1, 1)]
void cull_cs(uint3 id : SV_DispatchThreadID)
{
    if (id.x >= F.cell0.z)
        return;
    Plant p = plants[id.x];
    float3 rel = F.anchor_rel.xyz + to_ecef(p.pos.xyz + float3(0.0, 0.0, 0.25));
    float3 loc = to_local(rel);
    float dh = length(loc.xy);
    if (hashf(p.info.z) >= explicit_weight(dh))
        return;
    float4 c = mul(F.view_proj, float4(rel, 1.0));
    float d = length(rel);
    float px = 0.5 * F.anchor_rel.w / max(d, 0.05); // height of a half-metre plant
    // a sphere around the plant against the frustum, in clip units at this field of view
    float r = 1.2 * p.pos.w;
    float2 mx = c.w * 1.02 + r * (1.0 + float2(length(F.view_proj[0].xyz), length(F.view_proj[1].xyz)));
    if (F.wind.z < 0.5 && (c.w < -r || abs(c.x) > mx.x || abs(c.y) > mx.y))
        return;
    if (F.wind.z > 0.5)
    {
        // the plant's own sphere against the frustum planes
        float2 b = species[p.info.x].bound.xy * p.pos.w;
        float4 m = mul(F.view_proj, float4(F.anchor_rel.xyz + to_ecef(p.pos.xyz + float3(0.0, 0.0, b.x)), 1.0));
        float2 side = b.y * sqrt(1.0 + float2(dot(F.view_proj[0].xyz, F.view_proj[0].xyz), dot(F.view_proj[1].xyz, F.view_proj[1].xyz)));
        if (m.w < -b.y || abs(m.x) > m.w + side.x || abs(m.y) > m.w + side.y)
            return;
    }
    if (F.wind.x > 0.5)
        lean_out[id.x] = plant_lean(p);
    float j = 0.86 + 0.28 * hashf(p.info.z * 2654435769u);
    uint lod = px * j > 280.0 ? 0u : px * j > 95.0 ? 1u : px * j > 36.0 ? 2u : 3u;
    uint mesh = (p.info.x * VARIANTS + p.info.y) * LODS + lod;
    uint at;
    InterlockedAdd(args[mesh * 5u + 1u], 1u, at);
    if (at < CAP[lod])
        visible[(p.info.x * VARIANTS + p.info.y) * CAP_ALL + CAP_AT[lod] + at] = id.x;
    else
    {
        uint o;
        InterlockedAdd(args[mesh * 5u + 1u], 0xffffffffu, o);
    }
}

// ------------------------------------------------------------------ flowers.draw

struct VIn
{
    [[vk::location(0)]] float3 pos;
    [[vk::location(1)]] float4 nrm;
    [[vk::location(2)]] float2 uv;
    [[vk::location(3)]] uint mat;
};

struct VOut
{
    float4 pos : SV_Position;
    float3 n : NORMAL;
    float3 rel : REL;
    float4 uva : UVA; // u, v, openness, height above the root
    nointerpolation uint3 id : ID; // species, slot | random << 8, plant hash
    float2 motion : MOTION; // NDC, this frame to the last (vis.motion)
};

[shader("vertex")]
VOut plant_vs(VIn i, uint inst : SV_VulkanInstanceID)
{
    Plant p = plants[list[inst]];
    float cy = cos(p.pose.x), sy = sin(p.pose.x);
    float3 q = i.pos * p.pos.w;
    q.xy = float2(cy * q.x - sy * q.y, sy * q.x + cy * q.y);
    float3 n = i.nrm.xyz;
    n.xy = float2(cy * n.x - sy * n.y, sy * n.x + cy * n.y);
    // lean and wind: a cantilever, so the root stays put and the head moves most
    float4 lean = F.wind.x > 0.5 ? lean_in[list[inst]] : plant_lean(p);
    float2 bend = lean.xy;
    float z = max(q.z, 0.0);
    float k = z * z / (0.45 * p.pos.w + z);
    float3 last = q + float3(lean.zw * k, -0.5 * dot(lean.zw, lean.zw) * k);
    q.xy += bend * k;
    q.z -= 0.5 * dot(bend, bend) * k;
    n = normalize(n - float3(0.0, 0.0, 1.0) * dot(n.xy, bend) * 0.8);
    float3 rel = F.anchor_rel.xyz + to_ecef(p.pos.xyz + q);
    VOut o;
    o.pos = mul(F.view_proj, float4(rel, 1.0));
    o.motion = object_motion(F.view_proj, rel, F.anchor_rel.xyz + to_ecef(p.pos.xyz + last));
    o.n = to_ecef(n);
    o.rel = rel;
    o.uva = float4(i.uv, i.nrm.w, z);
    o.id = uint3(p.info.x, i.mat, p.info.z);
    return o;
}

// The plants also write vis.motion.
struct PlantTargets
{
    float4 ldr : SV_Target0;
    float4 surf : SV_Target1;
    float2 motion : SV_Target2;
};

struct Targets
{
    float4 ldr : SV_Target0;
    float4 surf : SV_Target1;
    float4 tint : SV_Target2; // flowers.tint
}

float vnoise(float2 x, uint salt)
{
    float2 i = floor(x);
    float2 f = x - i;
    f = f * f * (3.0 - 2.0 * f);
    int2 c = int2(i);
    float a = hashf(pcg4d(uint4(uint(c.x), uint(c.y), salt, 3u)).x);
    float b = hashf(pcg4d(uint4(uint(c.x + 1), uint(c.y), salt, 3u)).x);
    float d = hashf(pcg4d(uint4(uint(c.x), uint(c.y + 1), salt, 3u)).x);
    float e = hashf(pcg4d(uint4(uint(c.x + 1), uint(c.y + 1), salt, 3u)).x);
    return lerp(lerp(a, b, f.x), lerp(d, e, f.x), f.y);
}

// Line of half width w (in x units) at the integers of x, its mean kept under the footprint.
float ribs(float x, float w)
{
    float fw = max(abs(ddx(x)) + abs(ddy(x)), 1e-5);
    float t = abs(x - floor(x + 0.5));
    float a = 1.0 - smoothstep(w, w + max(fw, 0.10), t);
    return lerp(a, 2.0 * w, saturate(fw * 1.6 - 0.4));
}

static const uint COMPOSITE = 0u, LUPINE = 1u, PAINTBRUSH = 2u, PENSTEMON = 3u, MALLOW = 4u, SEGO = 5u, COLUMBINE = 6u, GERANIUM = 7u;

// Pigment pattern of an organ: reflectance factor and local colour from (u, v).
void pigment(Species S, uint form, uint slot, float2 uv, float r0, float hp, inout float3 R, inout float T, inout float bump)
{
    float u = uv.x, v = uv.y, au = abs(u);
    float fine = vnoise(float2(u * 5.0 + r0 * 91.0, v * 13.0), 5u);
    if (slot == 0u) // leaves: pale midrib, side veins, blotches; hair on the silver ones
    {
        float mid = 1.0 - smoothstep(0.03, 0.09 + fwidth(u), au);
        float side = ribs(v * 9.0 - au * 2.2, 0.06) * (1.0 - mid);
        R *= 0.84 + 0.36 * fine;
        R = lerp(R, R * 1.45 + 0.02, 0.7 * mid + 0.28 * side);
        R = lerp(R, float3(0.26, 0.20, 0.075), smoothstep(0.80, 1.05, v + 0.5 * (fine - 0.5)) * step(0.62, r0) * 0.8);
        // plants run from blue-green to yellow-green, leaves from old and dark to young
        R *= lerp(float3(0.78, 0.88, 1.04), float3(1.24, 1.12, 0.86), hp) * (0.78 + 0.44 * r0);
        bump = 0.35 * side + 0.5 * mid;
        T *= 1.0 - 0.5 * mid;
        return;
    }
    if (slot == 3u)
    {
        R *= (0.75 + 0.5 * fine) * lerp(float3(1.35, 0.85, 0.85), float3(1.0, 1.0, 1.0), smoothstep(0.0, 0.5, v + hp * 0.4));
        return;
    }
    float3 A = S.rgbt[4].rgb;
    // plants differ in pigment load, flowers on a plant in age
    R = pow(R, 0.86 + 0.30 * hp) * (0.86 + 0.28 * r0);
    if (form == COMPOSITE && slot == 1u)
    {
        // two pleats down each ray, orange toward the disc
        float pleat = ribs(u * 2.4, 0.08);
        R *= lerp(float3(0.86, 0.58, 0.5), float3(1.0, 1.0, 1.0), smoothstep(0.0, 0.45, v)) * (0.88 + 0.20 * fine) * (1.0 - 0.16 * pleat);
        bump = pleat;
    }
    else if (form == COMPOSITE && slot == 2u)
    {
        // disc florets on a staggered lattice: open and orange at the rim, green-brown inside
        float ring = (1.0 - v) * 0.0 + v;
        float2 c = float2(u * 15.0 + 0.5 * floor(ring * 7.0), ring * 7.0);
        float2 f = frac(c) - 0.5;
        float dotk = 1.0 - smoothstep(0.18, 0.48, length(f));
        float fw = max(fwidth(c.y), 1e-4);
        dotk = lerp(dotk, 0.42, saturate(fw * 2.0 - 0.3));
        float rim = 1.0 - smoothstep(0.35, 0.85, abs(v - 0.25) + 0.2);
        R = R * (0.28 + 1.25 * dotk) * lerp(float3(0.55, 0.62, 1.2), float3(1.15, 1.0, 0.9), saturate(rim + 0.35));
        bump = dotk;
    }
    else if (form == LUPINE)
    {
        // banner: pale eye with blue edges; wings: darker toward the tip
        if (slot == 4u) R = lerp(R, S.rgbt[1].rgb, smoothstep(0.15, 0.75, max(au, abs(v - 0.45) * 1.7)));
        else R *= lerp(1.25, 0.72, v) * (0.88 + 0.24 * fine);
        R = lerp(R, R * float3(1.35, 0.95, 0.90), hp * 0.6);
    }
    else if (form == PAINTBRUSH && slot == 1u)
    {
        R = lerp(float3(0.10, 0.13, 0.035), R, smoothstep(0.10, 0.50, v + 0.15 * (fine - 0.5)));
        R = lerp(R, A, 0.55 * hp) * (0.82 + 0.36 * fine);
        bump = ribs(u * 1.5, 0.08);
    }
    else if (form == PENSTEMON)
    {
        R *= (0.84 + 0.32 * fine) * lerp(float3(1.0, 1.0, 1.0), float3(1.5, 1.0, 0.9), hp * 0.5);
        if (slot == 1u) R = lerp(R, R * 0.55, ribs(u * 2.0, 0.07) * (1.0 - v));
    }
    else if (form == SEGO && slot == 1u)
    {
        // white, a yellow claw, a maroon crescent above the gland, fine green-lilac veins
        float arc = v + 0.10 * u * u;
        float vein = ribs(u * (4.5 + 3.0 * v), 0.05);
        R *= 0.93 + 0.10 * fine;
        R = lerp(R, R * float3(0.86, 0.84, 0.88), 0.5 * vein);
        R = lerp(S.rgbt[2].rgb * 1.05, R, smoothstep(0.27, 0.36, arc));
        float crescent = smoothstep(0.24, 0.28, arc) * (1.0 - smoothstep(0.33, 0.375, arc)) * (1.0 - smoothstep(0.62, 0.86, au));
        R = lerp(R, A, 0.92 * crescent);
        bump = 0.5 * vein;
    }
    else if (form == COLUMBINE && slot == 4u)
    {
        R = lerp(R, S.rgbt[1].rgb * float3(0.86, 0.88, 1.0), 0.35 * (1.0 - smoothstep(0.1, 0.6, v)) + 0.30 * hp);
        R *= 0.90 + 0.18 * fine - 0.10 * ribs(u * 2.5, 0.06);
        bump = ribs(u * 2.5, 0.06);
    }
    else if (form == GERANIUM && slot == 1u)
    {
        float vein = ribs(u * (3.0 + 2.0 * v), 0.055) * (1.0 - 0.6 * v);
        R = lerp(R, float3(0.72, 0.62, 0.68), (1.0 - smoothstep(0.02, 0.30, v)) * 0.7);
        R = lerp(R, A, 0.75 * vein) * (0.92 + 0.14 * fine);
        bump = 0.4 * vein;
    }
    else if (form == MALLOW && slot == 1u)
    {
        R = lerp(float3(0.52, 0.46, 0.09), R, smoothstep(0.04, 0.26, v)) * (0.88 + 0.22 * fine);
        R = lerp(R, A, 0.22 * ribs(u * (3.0 + 2.0 * v), 0.06));
    }
    else
        R *= 0.88 + 0.24 * fine;
}

// The bunchgrass the forbs stand in: leaf area above the soil, and its height (m).
static const float GRASS_LAI = 0.4;
static const float GRASS_TOP = 0.45;

[shader("fragment")]
PlantTargets plant_fs(VOut i)
{
    Species S = species[i.id.x];
    uint slot = i.id.y & 255u;
    float r0 = float((i.id.y >> 8u) & 255u) / 255.0;
    float hp = hashf(i.id.z * 747796405u);
    float3 R = S.rgbt[slot].rgb;
    float T = S.rgbt[slot].w;
    float bump = 0.0;
    pigment(S, uint(S.drift.w), slot, i.uva.xy, r0, hp, R, T, bump);
    float3 v = normalize(-i.rel);
    float3 n = normalize(i.n);
    // relief of veins and florets
    float3 dpx = ddx(i.rel), dpy = ddy(i.rel);
    float foot = max(length(dpx), length(dpy));
    float3 g = cross(dpy, n) * ddx(bump) + cross(n, dpx) * ddy(bump);
    float det = dot(dpx, cross(dpy, n));
    n = normalize(n - g * (0.00025 / (abs(det) + 0.02 * foot * foot + 1e-12)) * sign(det) * saturate(0.0015 / foot));
    if (dot(n, v) < 0.0)
        n = -n;
    float3 up = F.basis_u.xyz;
    float3 L = normalize(F.sun.xyz);
    float ndl = dot(n, L);
    float open = i.uva.z;
    // light through a petal keeps its colour and saturates: it passes the pigment twice
    float3 Tc = T * R * lerp(R / max(max(R.r, max(R.g, R.b)), 1e-3), float3(1.0, 1.0, 1.0), 0.35);
    if (slot == 0u) Tc = T * R * float3(1.25, 1.25, 0.12); // measured: red and green alike, almost no blue
    float3 spare = spare_light(R + Tc);
    R *= spare;
    Tc *= spare;
    // the stand's own leaves shade its lower part: Beer-Lambert over the leaf area above
    float lai = S.drift.x * S.green.z * (1.0 - saturate(i.uva.w / S.flower.w)) 
              + GRASS_LAI * (1.0 - saturate(i.uva.w / GRASS_TOP));
    float in_sun = lerp(0.35, 1.0, smoothstep(0.25, 0.85, open)) * exp(-0.80 * lai / max(dot(up, L), 0.25));
    open *= exp(-1.0 * lai);
    float3 direct = (max(ndl, 0.0) * R + max(-ndl, 0.0) * Tc + 0.12 * Tc) * in_sun;
    float3 h = normalize(v + L);
    float nh = saturate(dot(n, h));
    float gloss = 0.028;
    direct += gloss * pow(nh, 18.0) * step(0.0, ndl) * in_sun;
    float nu = dot(n, up);
    float3 sky = open * (R * (0.6 + 0.4 * nu) + Tc * (0.45 - 0.35 * nu));
    float3 ds = F.sun_w.rgb * direct;
    float3 all = ds + F.sky_w.rgb * sky;
    PlantTargets o;
    o.motion = i.motion;
    o.ldr = float4(all, 1.0);
    o.surf = float4(1.0, sun_part(direct, sky), 0.0, 1.0);
    return o;
}

// ------------------------------------------------------------------ flowers.drift

struct FsIn
{
    float4 pos : SV_Position;
};

[shader("vertex")]
FsIn fs_vs(uint vid : SV_VulkanVertexID)
{
    float2 p = float2(float((vid << 1) & 2u), float(vid & 2u));
    FsIn o;
    o.pos = float4(p * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

// Value noise byte field at finest-unit shift `shift` (place.rs `noise8`), in float.
float fnoise(uint2 u, float2 sub, uint shift, uint salt)
{
    uint2 c = u >> shift;
    float2 t = (float2(u & ((1u << shift) - 1u)) + sub) / float(1u << shift);
    float a = float(pcg4d(uint4(c.x, c.y, salt, shift)).x & 255u);
    float b = float(pcg4d(uint4(c.x + 1u, c.y, salt, shift)).x & 255u);
    float d = float(pcg4d(uint4(c.x, c.y + 1u, salt, shift)).x & 255u);
    float e = float(pcg4d(uint4(c.x + 1u, c.y + 1u, salt, shift)).x & 255u);
    return lerp(lerp(a, b, t.x), lerp(d, e, t.x), t.y);
}

static const float HERB_AREA = 0.30;
// Side area of the grass per m^2 of ground, and its top (m): at a grazing view forbs shorter than
// the grass disappear in it.
static const float GRASS_SIDE = 0.35;
static const float GRASS_TIP = 0.55;
static const float FLOWER_TOP = 1.0;
// Leaves keep their own brightness up to x (m) and take the ground's from y on (drift_fs).
static const float2 OWN_LEVEL = float2(58.0, 200.0);
static const float NOISE_SD = 49.3; // of one bilinear octave of bytes
static const uint DRIFT_SHIFT[3] = { 15u, 13u, 11u };
static const int FIELD = 256; // nodes per side of the drift field
static const float DRIFT_AMP[3] = { 0.375, 0.375, 0.25 };

[shader("fragment")]
Targets drift_fs(FsIn i)
{
    Targets o;
    o.tint = float4(0.0, 0.0, 0.0, 0.0);
    o.ldr = float4(0.0, 0.0, 0.0, 0.0);
    o.surf = float4(0.0, 0.0, 0.0, 0.0);
    int2 px = int2(i.pos.xy);
    float depth = depth_tex.Load(int3(px, 0));
    uint2 size;
    depth_tex.GetDimensions(size.x, size.y);
    float2 ndc = float2((float(px.x) + 0.5) / float(size.x) * 2.0 - 1.0, 1.0 - (float(px.y) + 0.5) / float(size.y) * 2.0);
    float4 wp = mul(F.inv_view_proj, float4(ndc, max(depth, 1e-30), 1.0));
    float3 p = wp.xyz / wp.w;
    float3 loc = to_local(p - F.anchor_rel.xyz);
    float3 rl = to_local(p);
    float d = length(p);
    float reach = 1.0 - smoothstep(F.lod.z, F.lod.w, d);
    float far = 1.0 - explicit_weight(length(rl.xy)); // tint where the plants fade out
    if (depth <= 0.0 || reach <= 0.0 || trees_surface.Load(int3(px, 0)).a > 0.0)
        return o;
    float3 up = F.basis_u.xyz;
    float4 tn = terrain_normal.Load(int3(px, 0));
    float3 gn = tn.w > 0.5 ? normalize(tn.xyz * 2.0 - 1.0) : up;
    reach *= smoothstep(0.62, 0.80, dot(gn, up));
    float2 f = float2(dot(F.l2f.xy, loc.xy), dot(F.l2f.zw, loc.xy));
    float2 uv = (f - float2(F.window.zw)) / float(1 << F.window.y) / float(F.window.x);
    float2 e = saturate(min(uv, 1.0 - uv) * 24.0);
    reach *= e.x * e.y;
    if (reach <= 0.0)
        return o;
    float3 v = -p / d;
    float sin_e = max(dot(v, gn), 0.03);
    // plants stand upright: their projected area follows the elevation of the view
    float el = saturate(dot(v, up));
    float2 fi = floor(f);
    uint2 absu = F.cell0.xy + uint2(int2(fi));
    float ul = length(F.l2f.xy);
    float foot = max(d / F.anchor_rel.w * ul, 1.0) * min(1.0 / sqrt(sin_e), 3.0);
    float keep[3];
    float lost = 0.0;
    for (uint k = 0u; k < 3u; k++)
    {
        keep[k] = saturate((float(1u << DRIFT_SHIFT[k]) / foot - 1.0) / 2.0);
        lost += DRIFT_AMP[k] * DRIFT_AMP[k] * (1.0 - keep[k] * keep[k]);
    }
    float sd = NOISE_SD * sqrt(lost);
    // clumps (place.rs, shift 9) and single plants, while a pixel can hold them
    bool skip = F.wind.y > 0.5;
    bool tint = far > 0.0 || !skip; // nearer, only the plants' shade on the ground is wanted
    float4 w[4];
    for (uint k = 0u; k < 4u; k++)
        w[k] = bloom_tex.SampleLevel(lin, float3(uv, float(k)), 0.0);
    // nothing blooms within 35 m of here
    float4 top = max(max(w[0], w[1]), max(w[2], w[3]));
    if (skip && max(max(top.x, top.y), max(top.z, top.w)) <= 0.004)
        return o;
    // the most the octaves after k can still add
    float rest[3];
    rest[2] = 0.0;
    rest[1] = DRIFT_AMP[2] * (127.5 + 127.5 * keep[2]);
    rest[0] = rest[1] + DRIFT_AMP[1] * (127.5 + 127.5 * keep[1]);
    float kc = saturate((512.0 / foot - 1.0) / 2.0), kp = saturate((192.0 / foot - 1.0) / 2.0);
    float clump = kc > 0.0 ? lerp(1.0, 0.25 + 1.5 * fnoise(absu, f - fi, 9u, 0x636cu) / 255.0, kc) : 1.0;
    float tf = 0.0, tg = 0.0, lai = 0.0;
    float3 cf = float3(0.0, 0.0, 0.0), cg = float3(0.0, 0.0, 0.0);
    // Octaves that the footprint keeps whole come summed from the field (place.rs): all three near
    // the camera, the two coarse ones farther out. `done`: octaves xs holds.
    float4 xs[4];
    uint done = 0u;
    for (uint set = 0u; set < 2u; set++)
    {
        uint o = 2u - set; // finest octave of the set
        uint shift = DRIFT_SHIFT[o];
        int2 node = int2(absu >> shift) - (set == 0u ? F.field.xy : F.field.zw);
        if (F.wind.w > 0.5 && done == 0u && keep[o] >= 1.0 && all(node >= int2(0, 0)) && all(node < int2(FIELD - 1, FIELD - 1)))
        {
            float2 t = (float2(absu & ((1u << shift) - 1u)) + f - fi) / float(1u << shift);
            float2 q = (float2(node) + t + 0.5) / float(FIELD);
            for (uint k = 0u; k < 4u; k++)
                xs[k] = field_tex.SampleLevel(lin, float3(q, float(set * 4u + k)), 0.0);
            done = o + 1u;
        }
    }
    uint n = min(F.cell0.w, MAX_SPECIES);
    for (uint s = 0u; s < n; s++)
    {
        float b = w[s >> 2u][s & 3u];
        if (b > 0.004)
        {
            Species S = species[s];
            // octaves under the footprint widen the edge, so the mean share stays (ADR 0010)
            float hw = sqrt(S.drift.z * S.drift.z + sd * sd * 4.5);
            float x = 0.0;
            bool alive = true; // this pixel can still lie in a drift
            if (done > 0u)
            {
                x = xs[s >> 2u][s & 3u];
                alive = !skip || x + rest[done - 1u] > S.drift.y - hw;
            }
            for (uint k = 0u; k < 3u; k++)
            {
                if (alive && k >= done)
                {
                    float nv = keep[k] > 0.0 ? fnoise(absu, f - fi, DRIFT_SHIFT[k], uint(S.green.w)) : 127.5;
                    x += DRIFT_AMP[k] * lerp(127.5, nv, keep[k]);
                    alive = !skip || x + rest[k] > S.drift.y - hw;
                }
            }
            if (alive)
            {
                float m = smoothstep(S.drift.y - hw, S.drift.y + hw, x);
                float lam = S.drift.x * m * b * clump;
                if (kp > 0.0)
                {
                    float q = fnoise(absu, f - fi, 7u, uint(S.green.w) + 1u) / 255.0;
                    lam *= lerp(1.0, 5.55 * q * q * q, kp); // E[q^3] is 0.18 for this noise
                }
                lai += lam * S.green.z;
                if (tint)
                {
                    float a = el < 0.574 ? lerp(S.flower.x, S.flower.y, saturate((el - 0.174) / 0.4)) : lerp(S.flower.y, S.flower.z, saturate((el - 0.574) / 0.411));
                    float g = el < 0.574 ? lerp(S.green.x, S.green.y, saturate((el - 0.174) / 0.4)) : lerp(S.green.y, S.green.z, saturate((el - 0.574) / 0.411));
                    float2 below = saturate(1.0 - S.flower.w * float2(1.0, 0.6) / GRASS_TIP); // flowers, leaves
                    float2 seen = exp(-GRASS_SIDE * below * sqrt(max(1.0 - sin_e * sin_e, 0.0)) / sin_e);
                    a *= seen.x;
                    g *= seen.y;
                    float3 pet = S.rgbt[1].rgb;
                    float3 through = S.rgbt[1].a * pet * lerp(pet / max(max(pet.r, max(pet.g, pet.b)), 1e-3), float3(1.0, 1.0, 1.0), 0.35);
                    pet *= spare_light(pet + through); // as plant_fs
                    uint form = uint(S.drift.w);
                    if (form == COMPOSITE) pet *= float3(0.90, 0.82, 0.8);
                    if (form == LUPINE) pet = lerp(pet, S.rgbt[4].rgb, 0.12);
                    if (form == PENSTEMON || form == COLUMBINE) pet = 0.5 * (pet + S.rgbt[4].rgb);
                    tf += lam * a;
                    cf += lam * a * pet;
                    tg += lam * g;
                    cg += lam * g * S.rgbt[0].rgb;
                }
            }
        }
    }
    // Flowers stand among leaves and grass (HERB_AREA of blades per m^2 of ground at flower
    // height), so at a grazing view they share the ray instead of saturating; standing on top
    // they win more than their area share (FLOWER_TOP).
    float all_t = tf * FLOWER_TOP + tg + HERB_AREA;
    float hit = 1.0 - exp(-all_t / sin_e);
    float vf = hit * tf * FLOWER_TOP / all_t;
    float vg = hit * tg / all_t;
    float cover = vf + vg;
    // Far ground is a satellite mean: its brightness already holds the leaves and their shade.
    // Painting a closed carpet over it in the leaves' own dark green drew a black patch on Olympus.
    float own = tn.w > 0.5 ? 1.0 - smoothstep(OWN_LEVEL.x, OWN_LEVEL.y, d) : 1.0;
    // near, the ground and low grass under a leafy stand get less light
    float shade = own * reach * (1.0 - exp(-0.7 * lai));
    if (max(cover * far, shade) < 0.001)
        return o;
    cover = max(cover, 1e-6);
    cf /= max(tf, 1e-7);
    // from above one sees the sunlit top leaves, along the ground their shaded sides: tools/handoff.sh
    cg *= float3(1.16, 1.09, 1.02) * lerp(0.90, 1.50, sin_e) / max(tg, 1e-7);
    // mean response of the near plants' shading over their facing directions
    float mu = max(dot(up, normalize(F.sun.xyz)), 0.0);
    float back = 0.5 - 0.5 * dot(v, normalize(F.sun.xyz)); // looking into the sun: transmitted
    float sunf = (0.30 + 0.38 * mu) * lerp(1.0, 0.72, back);
    float sung = (0.14 + 0.34 * mu) * lerp(1.0, 0.85, back);
    // The leaves' two parts of light: their own near, far their hue at the brightness of the ground
    // they cover, lit as terrain lights it (terrain_shade.slang).
    float3 leaf_sun = cg * sung, leaf_sky = cg * 0.62;
    if (own < 1.0)
    {
        const float3 luma = float3(0.2126, 0.7152, 0.0722);
        float gs = max(dot(gn, normalize(F.sun.xyz)), 0.0), gk = 0.6 + 0.4 * dot(gn, up);
        float3 light = F.sun_w.rgb * gs + F.sky_w.rgb * gk;
        float level = dot(terrain_color.Load(int3(px, 0)).rgb / max(light, 1e-6), luma);
        float3 hue = cg * (level / max(dot(cg, luma), 1e-6));
        leaf_sun = lerp(hue * gs, leaf_sun, own);
        leaf_sky = lerp(hue * gk, leaf_sky, own);
    }
    float3 direct = (vf * cf * sunf + vg * leaf_sun) / cover;
    float3 sky = (vf * cf * 0.95 + vg * leaf_sky) / cover;
    float3 all = F.sun_w.rgb * direct + F.sky_w.rgb * sky;
    float share = sun_part(direct, sky);
    float a = cover * far * reach;
    float both = 1.0 - (1.0 - a) * (1.0 - shade); // shade the ground, then lay the tint over it
    o.ldr = float4(all * a / max(both, 1e-6), both);
    // ground cover, not blades: it joins the grass canopy (b its direct share, a its coverage).
    // As blade coverage the resolve lit crests with the sun on the mountain behind them.
    o.surf = float4(0.0, 0.0, share, a);
    o.tint = float4(all, a);
    return o;
}
