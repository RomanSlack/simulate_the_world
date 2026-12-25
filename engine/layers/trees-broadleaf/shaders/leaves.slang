// trees_broadleaf leaves (layers/trees-broadleaf/src/crown.rs, proposed ADR 0094): every
// leaf is two folded triangles pulled from a 16 byte record. No alpha test, so the depth
// test rejects hidden leaves early. The number of leaves follows the tree's height in
// pixels and their size grows to keep the crown's leaf area.
// Output: trees_broadleaf.surface, as in broadleaf.slang.

#include "../../weather/shaders/crown.slang"

struct Frame // broadleaf.slang Frame, then this file's fields
{
    float4x4 view_proj;
    float4 enu_e;
    float4 enu_n;
    float4 enu_u;
    float4 sun;    // xyz sun direction (ENU); w radians per pixel
    float4 sun_w;  // direct weight S
    float4 sky_w;  // sky weight K; w snow-covered ground
    float4 misc;
    float4 plant_snow;
    float4 crown_gust[2];
    float4 leaf;   // x leaves per squared pixel of tree height; y > 0: fixed caster element edge (m); z 1 = tree sun map bound
};

struct LeafArch
{
    float4 box;     // xyz corner of the leaf box, w edge (archetype m)
    float4 crown_c; // xyz crown centre, w archetype height (m)
    float4 crown_r; // xyz crown radii, w species
    uint4 range;    // x first leaf, y leaves, z twig length (m, float bits)
    uint4 twigs;    // leafless crown: x first bare shoot, y shoots
};

struct Spec
{
    float4 refl;  // upper side diffuse reflectance; w blade length (m)
    float4 under; // lower side; w blade width over length
    float4 trans; // transmittance; w widest point along the blade
    float4 bark;
};

[[vk::binding(0, 0)]] ConstantBuffer<Frame> fr;
[[vk::binding(1, 0)]] StructuredBuffer<LeafArch> archs;
[[vk::binding(2, 0)]] StructuredBuffer<Spec> specs;
[[vk::binding(3, 0)]] StructuredBuffer<uint4> leaves;

struct VOut
{
    float4 pos : SV_Position;
    float3 n : NRM;                          // upper side normal (ENU)
    float3 wp : WP;                          // camera-relative ENU
    float2 blade : BLADE;                    // x across (-1 to 1), y along
    nointerpolation float4 light : LIGHT;    // sun transmission, sky access, scattered, resolved
    nointerpolation float3 tint : TINT;
    nointerpolation uint species : SPECIES;
    nointerpolation uint twig : TWIG;
    nointerpolation float2 snow : SNOW; // x: snow lies above this height across the twig (-1 to 1), y: 1 leafless crown
};

uint hash(uint x)
{
    x ^= x >> 16;
    x *= 0x7feb352du;
    x ^= x >> 15;
    x *= 0x846ca68bu;
    x ^= x >> 16;
    return x;
}
float h01(uint x) { return float(hash(x) >> 8) * (1.0 / 16777216.0); }
float3 yaw(float3 v, float2 r) { return float3(v.x * r.x - v.y * r.y, v.x * r.y + v.y * r.x, v.z); }

float3 unoct(uint x, uint y)
{
    float2 f = float2(float(x), float(y)) / 255.0 * 2.0 - 1.0;
    float3 n = float3(f, 1.0 - abs(f.x) - abs(f.y));
    float t = max(-n.z, 0.0);
    n.x += n.x >= 0.0 ? -t : t;
    n.y += n.y >= 0.0 ? -t : t;
    return normalize(n);
}

float cell_hash(float3 p, uint seed)
{
    int3 q = int3(floor(p));
    return h01(uint(q.x) * 73856093u ^ uint(q.y) * 19349663u ^ uint(q.z) * 83492791u ^ seed);
}

// Leafless crowns: one bare shoot per record as three thin tapered quads turned to the eye (the
// shoot and two side twigs), with the snow it holds on its upper side. CPU twin of the constants:
// TWIG_* in ../src/pass.rs.
static const float TWIG_M = 0.0045;
static const float TWIG_MIN_PX = 0.35;
static const float TWIG_CASTER_M = 0.12;
// Leaf optical depth to that of the bare shoots (projected area of 3 twigs over 11 leaves).
static const float BARE_DEPTH = 0.16;

// Reflectance of last year's shoots: dead and bare twigs measure 0.157, 0.127, 0.098 (ECOSTRESS,
// docs/research/measured-optics.md); hue by species from botanical descriptions (estimates).
float3 shoot_colour(uint species)
{
    float3 c = float3(0.157, 0.127, 0.098);           // box elder and others: grey-brown
    c = species == 0u ? float3(0.235, 0.190, 0.130) : c; // Fremont cottonwood: pale tan
    c = species == 1u ? float3(0.245, 0.195, 0.130) : c; // narrowleaf cottonwood: straw to ivory
    c = species == 3u ? float3(0.255, 0.175, 0.070) : c; // peachleaf willow: yellow-brown
    c = species == 4u ? float3(0.150, 0.125, 0.105) : c; // Gambel oak: grey
    c = species == 5u ? float3(0.215, 0.115, 0.062) : c; // coyote willow: red-brown
    return c;
}

VOut bare_vs(uint vid, float4 ipos, float2 irot, uint iseed, uint iarch)
{
    VOut o;
    LeafArch a = archs[iarch];
    uint quad = vid >> 2u;
    uint corner = vid & 3u;
    uint rank = quad / 3u;
    uint part = quad % 3u;
    uint4 rec = leaves[a.twigs.x + min(rank, a.twigs.y - 1u)];
    float scale = ipos.w;
    float2 rot = irot / max(length(irot), 1e-6);
    uint id = hash(rank * 2654435761u ^ iseed);
    bool caster = fr.leaf.y > 0.0;

    float height = a.crown_c.w * scale;
    float full = float(a.twigs.y) * min(scale * scale, 1.0);
    float pxm = max(length(ipos.xyz + float3(0.0, 0.0, 0.5 * height)), 0.5) * fr.sun.w;
    float want = full * min(TWIG_M / (caster ? TWIG_CASTER_M : TWIG_MIN_PX * pxm), 1.0);
    float k = clamp(want, min(24.0, full), full);
    // The last fifth of the drawn shoots grow in; the others widen to keep the area.
    float share = saturate((full - k) / (0.2 * full));
    float grow = lerp(1.0, saturate((k - float(rank)) / (0.2 * k)), share);
    float area = lerp(1.0, full / (0.9 * k), share);

    float3 lp = a.box.xyz + a.box.w * float3(float(rec.x & 65535u), float(rec.x >> 16u), float(rec.y & 65535u)) / 65535.0;
    float3 n = unoct((rec.y >> 16u) & 255u, rec.y >> 24u);
    float3 ta = normalize(cross(abs(n.z) < 0.9 ? float3(0.0, 0.0, 1.0) : float3(1.0, 0.0, 0.0), n));
    float3 bi = cross(n, ta);
    float ang = float(rec.z & 255u) * (6.2831853 / 256.0);
    float3 dir = ta * cos(ang) + bi * sin(ang);
    float len = asfloat(a.range.z) * (0.75 + 0.5 * h01(id + 21u));
    // From the shoot's foot; side twigs leave it alternately at 30 to 60 degrees.
    float3 foot = lp - dir * (0.5 * len);
    float wide = TWIG_M;
    if (part > 0u)
    {
        float s = part == 1u ? 0.30 + 0.2 * h01(id + 23u) : 0.55 + 0.2 * h01(id + 25u);
        foot += dir * (s * len);
        float phi = 6.2831853 * h01(id + 27u) + (part == 1u ? 0.0 : 2.6);
        float open = 0.55 + 0.5 * h01(id + 29u + part);
        dir = normalize(dir * cos(open) + (n * cos(phi) + cross(n, dir) * sin(phi)) * sin(open));
        len *= (part == 1u ? 0.62 : 0.42) * (0.7 + 0.6 * h01(id + 33u + part));
        wide *= 0.8;
    }
    float3 axis = yaw(dir, rot);
    float3 base = yaw(foot * scale, rot) + ipos.xyz;
    float3 eye = caster ? fr.sun.xyz : -normalize(base + axis * (0.5 * len));
    float3 across = cross(axis, eye);
    float al = length(across);
    across = al > 1e-3 ? across / al : normalize(cross(axis, float3(0.31, 0.54, 0.78)));
    across *= across.z < 0.0 ? -1.0 : 1.0; // blade.x runs upward

    // Snow lies on the shoot: thicker on level twigs, gone twig by twig as the load falls.
    float speed0 = length(fr.plant_snow.yz);
    float held = fr.plant_snow.x * (1.0 - 0.7 * smoothstep(1.0, 9.0, speed0)) * (1.0 - 0.85 * fr.plant_snow.w);
    float level = saturate(1.0 - 1.15 * axis.z * axis.z);
    float mine = saturate(1.4 * held - 0.8 * h01(id + 41u + part));
    float bark_w = wide * area * grow;
    float snow_w = 1.3 * bark_w * mine * level * saturate(across.z * 1.6);

    float side = corner == 1u ? 1.0 : (corner == 3u ? -1.0 : 0.0);
    float t = corner == 0u ? 0.0 : (corner == 2u ? 1.0 : 0.12);
    float half_w = 0.5 * (bark_w + snow_w);
    float3 w = base + axis * (t * len) - float3(0.0, 0.0, 0.05 * len * t * t) + across * (side * half_w + 0.5 * snow_w * (t < 1.0 ? 1.0 : 0.0));

    // Wind: the stem bend of broadleaf.slang.
    float2 air = float2(fr.enu_e.w, fr.enu_n.w);
    float up = max(0.0, lp.z * scale);
    float flex = .0012 + .0008 * (float(iseed & 255u) / 255.);
    float3 root = ipos.x * fr.enu_e.xyz + ipos.y * fr.enu_n.xyz + ipos.z * fr.enu_u.xyz;
    w.xy += crown_pressure(root, fr.crown_gust) * air * (flex * up * up / ((3. + up) * (1. + .035 * length(air))));
    float3 e = w.x * fr.enu_e.xyz + w.y * fr.enu_n.xyz + w.z * fr.enu_u.xyz;
    o.pos = float(rank) >= k || grow <= 0.0 ? float4(2.0, 2.0, 0.5, 1.0) : mul(fr.view_proj, float4(e, 1.0));
    o.wp = w;
    o.n = across;
    o.blade = float2(side, t);
    o.species = uint(a.crown_r.w);
    o.twig = 1u;
    o.snow = float2(1.0 - 2.0 * snow_w / max(bark_w + snow_w, 1e-6), 1.0);

    float3 dp = float3(float((rec.z >> 16u) & 255u), float(rec.w & 255u), float((rec.w >> 16u) & 255u)) * (BARE_DEPTH / 28.0);
    float3 dn = float3(float(rec.z >> 24u), float((rec.w >> 8u) & 255u), float(rec.w >> 24u)) * (BARE_DEPTH / 28.0);
    float3 sl = yaw(fr.sun.xyz, float2(rot.x, -rot.y));
    float3 toward = float3(sl.x >= 0.0 ? dp.x : dn.x, sl.y >= 0.0 ? dp.y : dn.y, sl.z >= 0.0 ? dp.z : dn.z);
    float away = length(cross(e, fr.sun.x * fr.enu_e.xyz + fr.sun.y * fr.enu_n.xyz + fr.sun.z * fr.enu_u.xyz));
    float mapped = fr.leaf.z * (1.0 - smoothstep(205.0, 250.0, away));
    float sun = exp(-dot(toward, sl * sl) * lerp(1.0, 0.15, mapped));
    float sky = 0.44 * exp(-0.8 * dp.z)
              + 0.12 * (exp(-0.8 * dp.x) + exp(-0.8 * dn.x) + exp(-0.8 * dp.y) + exp(-0.8 * dn.y))
              + 0.08 * exp(-0.8 * dn.z);
    o.light = float4(sun, sky, 0.0, 1.0);
    o.tint = shoot_colour(o.species) * (0.72 + 0.56 * h01(id)) * (0.88 + 0.24 * h01(iseed ^ 0x9a21u));
    return o;
}

// Length factor of one leaf (x) and area factor of all (y) when `k` of `full` leaves are drawn.
// The last fifth of the drawn leaves grow in, so nothing pops. The band closes toward the
// full count, where every leaf has its own size.
float2 leaf_lod(float rank, float k, float full)
{
    float band = min(0.2 * k, full - k);
    return float2(saturate((k - rank) / max(band, 1e-3)), full / (k - band * 2.0 / 3.0));
}

[shader("vertex")]
VOut leaves_vs(uint vid : SV_VulkanVertexID,
               [[vk::location(4)]] float4 ipos, [[vk::location(5)]] float2 irot,
               [[vk::location(6)]] uint iseed, [[vk::location(7)]] uint iarch)
{
    if (fr.misc.w > 0.5)
        return bare_vs(vid, ipos, irot, iseed, iarch);
    VOut o;
    o.snow = float2(1.0, 0.0);
    LeafArch a = archs[iarch];
    Spec s = specs[uint(a.crown_r.w)];
    uint index = vid >> 2u;
    uint corner = vid & 3u;
    uint rank = index - a.range.x;
    uint4 rec = leaves[index];
    float scale = ipos.w;

    // Leaves to draw, continuous in distance. Smaller trees carry fewer leaves of the
    // same size.
    float full = float(a.range.y) * min(scale * scale, 1.0);
    float height = a.crown_c.w * scale;
    float px = height / (max(length(ipos.xyz + float3(0.0, 0.0, 0.5 * height)), 0.5) * fr.sun.w);
    float want = fr.leaf.x * px * px;
    if (fr.leaf.y > 0.0)
        want = full * s.refl.w * s.refl.w / (fr.leaf.y * fr.leaf.y);
    float k = clamp(want, min(24.0, full), full);
    float2 lod = leaf_lod(float(rank), k, full);
    float grow = lod.x, area = lod.y;
    float size = float((rec.z >> 8u) & 255u) / 128.0;
    bool twig = ((rec.z >> 8u) & 255u) == 255u;
    float len = s.refl.w * size * sqrt(area) * grow * max(1.0, scale);
    bool gone = float(rank) >= k;

    float3 lp = a.box.xyz + a.box.w * float3(float(rec.x & 65535u), float(rec.x >> 16u), float(rec.y & 65535u)) / 65535.0;
    float3 n = unoct((rec.y >> 16u) & 255u, rec.y >> 24u);
    float3 ta = normalize(cross(abs(n.z) < 0.9 ? float3(0.0, 0.0, 1.0) : float3(1.0, 0.0, 0.0), n));
    float3 bi = cross(n, ta);
    float ang = float(rec.z & 255u) * (6.2831853 / 256.0);
    float3 along = ta * cos(ang) + bi * sin(ang);
    float3 across = cross(n, along);

    // Kite with a raised rim: corner 0 stalk, 1 right, 2 tip, 3 left.
    float side = corner == 1u ? 1.0 : (corner == 3u ? -1.0 : 0.0);
    float t = corner == 0u ? 0.0 : (corner == 2u ? 1.0 : s.trans.w);
    float half_w = 0.5 * s.under.w;
    float fold = 0.25;
    float3 q = along * (t - 0.4) + across * (side * half_w) + n * (abs(side) * half_w * fold - 0.10 * t * t);
    if (twig)
    {
        // A bare shoot, 5 mm across. Fewer twigs are drawn wider, never longer.
        len = asfloat(a.range.z);
        q = along * (t - 0.5) + across * (side * min(0.0028 * area * grow, 0.06) / len);
    }
    float3 nv = normalize(n - across * (side * fold * 1.6) + along * (0.35 * (t - 0.4)));

    float3 w = yaw(lp * scale + q * len, irot);
    // Wind: the stem bend of broadleaf.slang, and each blade trembles on its stalk.
    float2 air = float2(fr.enu_e.w, fr.enu_n.w);
    float speed = length(air);
    float up = max(0.0, lp.z * scale);
    float flex = .0012 + .0008 * (float(iseed & 255u) / 255.);
    float3 root = ipos.x * fr.enu_e.xyz + ipos.y * fr.enu_n.xyz + ipos.z * fr.enu_u.xyz;
    float gust = crown_pressure(root, fr.crown_gust);
    w += ipos.xyz;
    w.xy += gust * air * (flex * up * up / ((3. + up) * (1. + .035 * speed)));
    float3 e = w.x * fr.enu_e.xyz + w.y * fr.enu_n.xyz + w.z * fr.enu_u.xyz;
    o.pos = gone ? float4(2.0, 2.0, 0.5, 1.0) : mul(fr.view_proj, float4(e, 1.0));
    o.wp = w;
    o.n = yaw(nv, irot);
    o.blade = float2(side, t);
    o.species = uint(a.crown_r.w);
    uint id = hash(rank * 2654435761u ^ iseed);
    o.twig = twig ? 1u : 0u;

    // Optical depth toward the sun and the sky from the six stored axes.
    float3 dp = float3(float((rec.z >> 16u) & 255u), float(rec.w & 255u), float((rec.w >> 16u) & 255u)) / 28.0;
    float3 dn = float3(float(rec.z >> 24u), float((rec.w >> 8u) & 255u), float(rec.w >> 24u)) / 28.0;
    float3 sl = yaw(fr.sun.xyz, float2(irot.x, -irot.y));
    float3 toward = float3(sl.x >= 0.0 ? dp.x : dn.x, sl.y >= 0.0 ? dp.y : dn.y, sl.z >= 0.0 ? dp.z : dn.z);
    float depth = dot(toward, sl * sl);
    // Within its range the tree sun map already holds the blockers more than half a metre
    // away; the stored depth then adds only the neighbouring twigs.
    float away = length(cross(e, fr.sun.x * fr.enu_e.xyz + fr.sun.y * fr.enu_n.xyz + fr.sun.z * fr.enu_u.xyz));
    float mapped = fr.leaf.z * (1.0 - smoothstep(205.0, 250.0, away));
    float clear = exp(-depth * lerp(1.0, 0.15, mapped));
    // Sun flecks: twig-sized patches are lit or shaded, single leaves vary within them.
    float fleck = 0.65 * cell_hash(lp * scale * 3.1, iseed) + 0.35 * h01(id + 3u);
    float resolved = saturate(1.6 - sqrt(area) * 0.22);
    float lit = smoothstep(-0.16, 0.16, clear - (0.08 + 0.84 * fleck));
    float sun = lerp(clear, lit, 0.35 + 0.55 * resolved);
    float sky = 0.44 * exp(-0.8 * dp.z)
              + 0.12 * (exp(-0.8 * dp.x) + exp(-0.8 * dn.x) + exp(-0.8 * dp.y) + exp(-0.8 * dn.y))
              + 0.08 * exp(-0.8 * dn.z);
    // Light that already met one or more leaves reaches further in, and is greener.
    float soft = exp(-0.35 * depth) * (1.0 - 0.7 * sun);
    o.light = float4(sun, sky, soft, resolved);

    // Colour of the tree, the bough and the leaf. Hue moves between blue-green and
    // yellow-green; a few leaves are yellowing or dead.
    float ht = h01(iseed ^ 0x51f3u), vt = h01(iseed ^ 0x9a21u);
    float hb = cell_hash(lp * 0.45, iseed + 5u) - 0.5;
    float hl = h01(id + 7u) - 0.5;
    float warm = (ht - 0.5) * 0.42 + hb * 0.25 + hl * 0.32 * resolved;
    float3 tint = float3(1.0 + warm, 1.0 + 0.25 * warm, 1.0 - 0.6 * warm) * (0.8 + 0.4 * vt) * (1.0 + 0.45 * hl * resolved + 0.2 * hb);
    if (h01(id + 11u) < 0.018 * resolved)
        tint *= float3(2.3, 1.25, 0.8);
    o.tint = twig ? float3(0.85 + 0.3 * h01(id)) : tint;
    return o;
}

float3 ground_bounce(float3 n)
{
    float3 rho = lerp(float3(.20, .17, .11), float3(.81, .84, .86), fr.sky_w.w);
    return rho * (fr.sun_w.rgb * max(fr.sun.z, 0.0) + fr.sky_w.rgb) * (0.5 - 0.5 * n.z);
}

float4 bare_twig(VOut i)
{
    float3 v = -normalize(i.wp);
    float x = i.blade.x;
    // A round twig (or the round back of its snow) seen from the side.
    // Thinner than about two pixels, snow and bark blend into one tone instead of flickering.
    float across_px = 2.0 / max(fwidth(x), 1e-3);
    float white = lerp(0.5 * (1.0 - i.snow.x), float(x > i.snow.x), smoothstep(1.5, 3.5, across_px));
    float3 a = normalize(i.n);
    float3 f = normalize(v - a * dot(v, a));
    float3 n = normalize(f * sqrt(saturate(1.0 - 0.9 * x * x)) + a * (0.95 * x));
    float3 rho = lerp(i.tint, float3(0.93, 0.95, 0.96), white);
    float nl = dot(n, fr.sun.xyz);
    // Snow on a twig is small and porous: light passes through and round it.
    float3 direct = fr.sun_w.rgb * i.light.x * rho * lerp(saturate(nl), 0.75 * saturate(nl) + 0.18, white);
    float3 sky = fr.sky_w.rgb * i.light.y * rho * (0.62 + 0.38 * n.z) + ground_bounce(n) * rho * 0.9;
    float3 sum = direct + sky;
    float3 y = float3(0.25, 0.6, 0.15);
    return float4(sum, 1.0 + saturate(dot(direct, y) / max(dot(sum, y), 1e-8)));
}

[shader("fragment")]
float4 leaves_fs(VOut i, bool front : SV_IsFrontFace) : SV_Target0
{
    if (i.snow.y > 0.5)
        return bare_twig(i);
    Spec s = specs[i.species];
    float3 v = -normalize(i.wp);
    float3 upper = normalize(i.n);
    // Which side is seen follows the triangle, not the smoothed normal.
    float3 face = cross(ddx(i.wp), ddy(i.wp));
    face *= dot(face, v) < 0.0 ? -1.0 : 1.0;
    bool top = dot(upper, face) >= 0.0;
    float3 n = top ? upper : -upper;
    float3 l = fr.sun.xyz;
    float resolved = i.light.w;

    float3 refl = (top ? s.refl.rgb : s.under.rgb) * i.tint;
    float3 trans = s.trans.rgb * i.tint;
    if (i.twig != 0u)
    {
        refl = (s.bark.rgb + 0.04) * i.tint;
        trans = 0.0;
    }
    // Veins: paler ribs, and they stay dark against the light.
    float rib = resolved * (1.0 - smoothstep(0.03, 0.14, abs(i.blade.x)));
    refl *= 1.0 + 0.3 * rib;
    trans *= 1.0 - 0.45 * rib;

    float nl = dot(n, l);
    float nv = max(dot(n, v), 0.05);
    float3 h = normalize(l + v);
    float nh = saturate(dot(n, h));
    float rough = (top ? 0.32 : 0.62) + 0.22 * (1.0 - resolved);
    float a2 = rough * rough;
    float den = nh * nh * (a2 - 1.0) + 1.0;
    float F = 0.05 + 0.95 * pow(1.0 - saturate(dot(h, v)), 5.0);
    float kg = 0.5 * rough;
    float nls = saturate(nl);
    float spec = 0.25 * a2 * F / (den * den * (nls * (1.0 - kg) + kg) * (nv * (1.0 - kg) + kg)) * nls;
    // Reflected sky: Karis 2014 fit of the rough environment term.
    float4 r4 = sqrt(rough) * float4(-1.0, -0.0275, -0.572, 0.022) + float4(1.0, 0.0425, 1.04, -0.04);
    float a004 = min(r4.x * r4.x, exp2(-9.28 * nv)) * r4.x + r4.y;
    float sheen = 0.04 * (-1.04 * a004 + r4.z) + 1.04 * a004 + r4.w;

    float3 direct = fr.sun_w.rgb * i.light.x * (refl * nls + trans * saturate(-nl) + min(spec, 1.5));
    float3 around = refl * (0.62 + 0.38 * n.z) + trans * (0.62 - 0.38 * n.z);
    float3 sky = fr.sky_w.rgb * i.light.y * (around + 1.35 * sheen * (0.6 + 0.4 * n.z));
    float3 r = s.refl.rgb + s.trans.rgb;
    float3 inner = fr.sun_w.rgb * saturate(fr.sun.z + 0.25) * i.light.z * r * r * 0.5;
    sky += ground_bounce(n) * refl * (0.25 + 0.75 * i.light.y) * 0.7;
    direct += inner;
    float3 sum = direct + sky;
    float3 y = float3(0.25, 0.6, 0.15);
    return float4(sum, 1.0 + saturate(dot(direct, y) / max(dot(sum, y), 1e-8)));
}
