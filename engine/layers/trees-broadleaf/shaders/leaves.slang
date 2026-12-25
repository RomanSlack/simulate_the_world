// trees_broadleaf leaves (layers/trees-broadleaf/src/crown.rs, proposed ADR 0094): every
// leaf is two folded triangles pulled from a 16 byte record. No alpha test, so the depth
// test rejects hidden leaves early. The number of leaves follows the tree's height in
// pixels and their size grows to keep the crown's leaf area.
// Output: trees_broadleaf.surface, as in broadleaf.slang.

#include "../../plant-motion/shaders/sway.slang"
#include "../../ecology/shaders/autumn_leaf.slang"
#include "aspen.slang"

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
    float4 wind_field[WIND_ROWS]; // layers/wind
    float4 leaf;   // x leaves per squared pixel of tree height; y > 0: fixed caster element edge (m); z 1 = tree sun map bound; w day of year + the camera's elevation (m) / 10000
};

struct LeafArch
{
    float4 box;     // xyz corner of the leaf box, w edge (archetype m)
    float4 crown_c; // xyz crown centre, w archetype height (m)
    float4 crown_r; // xyz crown radii, w species
    uint4 range;    // x first leaf, y leaves, z length of a twig piece (m), w extinction per m (float bits)
    uint4 twigs;    // leafless crown: x first bare shoot, y shoots
};

struct Spec
{
    float4 refl;  // upper side diffuse reflectance; w blade length (m)
    float4 under; // lower side; w blade width over length
    float4 trans; // transmittance; w widest point along the blade
    float4 bark;  // w stalk below the blade, over its length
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
    nointerpolation float3 cut : CUT;        // outline of a near leaf: 0 kite to 1 blade with a stalk; widest point; foot of the stalk
    nointerpolation float4 light : LIGHT;    // sun transmission, sky access, scattered, resolved
    nointerpolation float3 tint : TINT;
    nointerpolation float4 fall_refl : FALL_REFL; // autumn reflectance; w: share turned
    nointerpolation float3 fall_trans : FALL_TRANS;
    nointerpolation uint species : SPECIES;
    nointerpolation uint twig : TWIG;
    nointerpolation float2 snow : SNOW; // x: snow lies above this height across the twig (-1 to 1), y: 1 leafless crown
    float2 motion : MOTION;                  // NDC, this frame to the last (vis.motion)
};

// Autumn group of a species (src/species.rs order): cottonwoods, box elder and willows, Gambel oak.
uint autumn_kind(uint species) { return species == 4u ? AUT_OAK : species < 6u ? AUT_VALLEY : AUT_NONE; }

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

// The unit sun direction in the crown's own frame. The length of `r` is the width of a thinned
// aspen stem (pass.rs), which must not count as a longer way through the leaves.
float3 sun_in_crown(float3 sun, float2 r)
{
    float w = max(length(r), 1e-6);
    return yaw(sun, float2(r.x / w, -r.y / w));
}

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

// Leafless crowns: the twig pieces of the crown alone, each a thin ribbon turned to the eye, with
// the snow it holds on its upper side. CPU twin of the constants: TWIG_* in ../src/pass.rs.
static const float TWIG_M = 0.0045; // mean over the four thickness classes
static const float TWIG_MIN_PX = 0.35;
static const float TWIG_CASTER_M = 0.12;
// Leaf optical depth to that of the bare shoots (projected area of the twig pieces over that of the leaves).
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
    uint rank = quad;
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
    // Pieces join end to end into bent shoots: exact length, width by thickness class (leaves_vs).
    float len = asfloat(a.range.z);
    float3 foot = lp - dir * (0.5 * len);
    len *= scale;
    float side = corner == 1u || corner == 2u ? 1.0 : -1.0;
    float t = corner >= 2u ? 1.0 : 0.0;
    float wide = 2.0 * (0.0036 - 0.00065 * (float(((rec.z >> 8u) & 255u) - 252u) + t));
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
    float mine = saturate(1.4 * held - 0.8 * h01(id + 41u));
    float bark_w = wide * area * grow;
    float snow_w = 1.3 * bark_w * mine * level * saturate(across.z * 1.6);

    float half_w = 0.5 * (bark_w + snow_w);
    float3 w = base + axis * (t * len) + across * (side * half_w + 0.5 * snow_w);

    // Wind: the shoots ride on the crown's wood (layers/plant-motion), as the leaves do.
    float3 root = ipos.x * fr.enu_e.xyz + ipos.y * fr.enu_n.xyz + ipos.z * fr.enu_u.xyz;
    float3 off = yaw(lp * scale, rot);
    float tall = max((a.crown_c.z + a.crown_r.z) * scale, 0.5);
    float4 rnd = float4(h01(iseed), h01(iseed + 1u), h01(iseed + 2u), h01(iseed + 3u));
    float4 air = wind_pair(fr.wind_field, root, 1.2);
    float3 b = w + tree_sway_in(fr.wind_field, 1u, air.zw, off, tall, rnd, false);
    w += tree_sway_in(fr.wind_field, 0u, air.xy, off, tall, rnd, false);
    float3 e = w.x * fr.enu_e.xyz + w.y * fr.enu_n.xyz + w.z * fr.enu_u.xyz;
    float3 was = b.x * fr.enu_e.xyz + b.y * fr.enu_n.xyz + b.z * fr.enu_u.xyz;
    o.pos = float(rank) >= k || grow <= 0.0 ? float4(2.0, 2.0, 0.5, 1.0) : mul(fr.view_proj, float4(e, 1.0));
    o.motion = object_motion(fr.view_proj, e, was);
    o.cut = float3(0.0, 0.5, 0.0);
    o.fall_refl = float4(0.0);
    o.fall_trans = float3(0.0);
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

// Path (m, archetype) from p along d to the edge of the crown ellipsoid.
float crown_path(LeafArch a, float3 p, float3 d)
{
    float3 q = (p - a.crown_c.xyz) / a.crown_r.xyz;
    float3 e = d / a.crown_r.xyz;
    float A = dot(e, e), B = dot(q, e), C = dot(q, q) - 1.0;
    return C >= 0.0 ? 0.0 : (sqrt(B * B - A * C) - B) / A;
}

// Width of the kite that holds a cut outline, over the width of the blade.
static const float CUT_W = 1.34;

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
    // Most of an aspen's height is bare stem: count leaves by the crown's own pixels (pass.rs).
    if (uint(a.crown_r.w) == SP_ASPEN)
        want *= min(5.0 * a.crown_r.x * a.crown_r.z / (a.crown_c.w * a.crown_c.w), 1.0);
    if (fr.leaf.y > 0.0)
        want = full * s.refl.w * s.refl.w / (fr.leaf.y * fr.leaf.y);
    float k = clamp(want, min(24.0, full), full);
    float2 lod = leaf_lod(float(rank), k, full);
    float grow = lod.x, area = lod.y;
    float size = float((rec.z >> 8u) & 255u) / 128.0;
    uint code = (rec.z >> 8u) & 255u;
    bool twig = code >= 252u;
    float len = s.refl.w * size * sqrt(area) * grow * max(1.0, scale);
    bool gone = float(rank) >= k;

    float3 lp = a.box.xyz + a.box.w * float3(float(rec.x & 65535u), float(rec.x >> 16u), float(rec.y & 65535u)) / 65535.0;
    float3 n = unoct((rec.y >> 16u) & 255u, rec.y >> 24u);
    float3 ta = normalize(cross(abs(n.z) < 0.9 ? float3(0.0, 0.0, 1.0) : float3(1.0, 0.0, 0.0), n));
    float3 bi = cross(n, ta);
    float ang = float(rec.z & 255u) * (6.2831853 / 256.0);
    float3 along = ta * cos(ang) + bi * sin(ang);
    float3 across = cross(n, along);

    // From about 5 to 12 pixels long, a leaf changes from the kite to a cut outline
    // (leaves_near_fs) on a wider kite that holds its rounded shoulders.
    float span = len / (max(length(yaw(lp * scale, irot) + ipos.xyz), 0.3) * fr.sun.w);
    float cut = twig || fr.leaf.y > 0.0 ? 0.0 : smoothstep(5.0, 12.0, span);
    o.cut = float3(cut, s.trans.w, -s.bark.w * cut);

    // Kite with a raised rim: corner 0 stalk, 1 right, 2 tip, 3 left.
    float side = corner == 1u ? 1.0 : (corner == 3u ? -1.0 : 0.0);
    float t = corner == 0u ? o.cut.z : (corner == 2u ? 1.0 : s.trans.w);
    float half_w = 0.5 * s.under.w * lerp(1.0, CUT_W, cut);
    float fold = 0.25;
    // Wind (layers/plant-motion): the crown moves as its wood does, and each blade twists and
    // swings on its flat stalk, faster than any branch. Merged far leaves keep still.
    float3 root = ipos.x * fr.enu_e.xyz + ipos.y * fr.enu_n.xyz + ipos.z * fr.enu_u.xyz;
    float3 off = yaw(lp * scale, irot);
    float tall = max((a.crown_c.z + a.crown_r.z) * scale, 0.5);
    float4 rnd = float4(h01(iseed), h01(iseed + 1u), h01(iseed + 2u), h01(iseed + 3u));
    float loose = twig ? 0.0 : saturate(1.6 - sqrt(area) * 0.22);
    float4 air = wind_pair(fr.wind_field, root, 1.2);
    float blow = length(air.xy);
    float2 twist; // this frame, last frame (rad)
    twist.x = 0.75 * loose * leaf_flutter(fr.wind_field, 0u, blow, h01(index ^ iseed));
    twist.y = 0.75 * loose * leaf_flutter(fr.wind_field, 1u, blow, h01(index ^ iseed));
    float2x3 qs;
    [unroll] for (uint f = 0u; f < 2u; f++)
    {
        float c1 = cos(twist[f]), s1 = sin(twist[f]);
        float3 ac = across * c1 + n * s1;
        float3 nt = n * c1 - across * s1;
        qs[f] = along * (t - 0.4) + ac * (side * half_w + 0.35 * s1 * t) + nt * (abs(side) * half_w * fold - 0.10 * t * t);
    }
    float3 q = qs[0];
    if (twig)
    {
        // A piece of a bare shoot, 7 mm across at the wood and 2 mm at the tip, turned to the
        // camera: a flat ribbon would vanish edge on. Fewer twigs are drawn wider, never
        // longer, and a near one stays at least 0.7 pixels wide, up to twice its width, so that it
        // does not break up.
        if (fr.leaf.y == 0.0)
        {
            float3 view = yaw(yaw(lp * scale, irot) + ipos.xyz, float2(irot.x, -irot.y));
            across = normalize(cross(along, view) + 1e-5 * across);
            n = cross(along, across);
            n *= dot(n, view) > 0.0 ? -1.0 : 1.0;
        }
        side = corner == 1u || corner == 2u ? 1.0 : -1.0;
        t = corner >= 2u ? 1.0 : 0.0;
        len = asfloat(a.range.z) * scale;
        float half_m = 0.0036 - 0.00065 * (float(code - 252u) + t);
        float hair = fr.leaf.y > 0.0 ? 0.0 : min(0.35 * length(ipos.xyz + float3(0.0, 0.0, 0.5 * height)) * fr.sun.w, 2.0 * half_m);
        q = along * (t - 0.5) + across * (side * grow * max(min(half_m * area, 0.06), hair) / len);
        qs[1] = q;
    }
    float3 across_now = across * cos(twist.x) + n * sin(twist.x);
    float3 n_now = n * cos(twist.x) - across * sin(twist.x);
    float3 nv = normalize(n_now - across_now * (side * fold * 1.6) + along * (0.35 * (t - 0.4)));

    float3 b = off + yaw(qs[1] * len, irot) + ipos.xyz + tree_sway_in(fr.wind_field, 1u, air.zw, off, tall, rnd, false);
    float3 w = off + yaw(q * len, irot) + ipos.xyz + tree_sway_in(fr.wind_field, 0u, air.xy, off, tall, rnd, false);
    float3 e = w.x * fr.enu_e.xyz + w.y * fr.enu_n.xyz + w.z * fr.enu_u.xyz;
    float3 was = b.x * fr.enu_e.xyz + b.y * fr.enu_n.xyz + b.z * fr.enu_u.xyz;
    o.pos = gone ? float4(2.0, 2.0, 0.5, 1.0) : mul(fr.view_proj, float4(e, 1.0));
    o.motion = object_motion(fr.view_proj, e, was);
    o.wp = w;
    o.n = yaw(nv, irot);
    o.blade = float2(side, t);
    o.species = uint(a.crown_r.w);
    uint id = hash(rank * 2654435761u ^ iseed);
    o.twig = twig ? 1u : 0u;

    // Optical depth toward the sun and the sky from the six stored axes.
    float3 dp = float3(float((rec.z >> 16u) & 255u), float(rec.w & 255u), float((rec.w >> 16u) & 255u)) / 28.0;
    float3 dn = float3(float(rec.z >> 24u), float((rec.w >> 8u) & 255u), float(rec.w >> 24u)) / 28.0;
    float3 sl = sun_in_crown(fr.sun.xyz, irot);
    float3 toward = float3(sl.x >= 0.0 ? dp.x : dn.x, sl.y >= 0.0 ? dp.y : dn.y, sl.z >= 0.0 ? dp.z : dn.z);
    float depth = dot(toward, sl * sl);
    // The rest of the crown: the tree sun map where it reaches, else the mean density.
    float away = length(cross(e, fr.sun.x * fr.enu_e.xyz + fr.sun.y * fr.enu_n.xyz + fr.sun.z * fr.enu_u.xyz));
    float mapped = fr.leaf.z * (1.0 - smoothstep(205.0, 250.0, away));
    float ext = asfloat(a.range.w);
    float far = ext * max(crown_path(a, lp, sl) - 1.0, 0.0);
    float clear = exp(-0.55 * depth - far * (1.0 - mapped));
    // Sun flecks: twig-sized patches are lit or shaded, single leaves vary within them.
    float fleck = 0.65 * cell_hash(lp * scale * 3.1, iseed) + 0.35 * h01(id + 3u);
    float resolved = saturate(1.6 - sqrt(area) * 0.22);
    float lit = smoothstep(-0.16, 0.16, clear - (0.08 + 0.84 * fleck));
    float sun = lerp(clear, lit, 0.35 + 0.55 * resolved);
    float3 outward = normalize((lp - a.crown_c.xyz) / a.crown_r.xyz + float3(0.0, 0.0, 0.3));
    float deep = exp(-0.55 * ext * max(min(crown_path(a, lp, float3(0.0, 0.0, 1.0)), crown_path(a, lp, outward)) - 1.0, 0.0));
    float sky = 0.44 * exp(-0.8 * dp.z)
              + 0.12 * (exp(-0.8 * dp.x) + exp(-0.8 * dn.x) + exp(-0.8 * dp.y) + exp(-0.8 * dn.y))
              + 0.08 * exp(-0.8 * dn.z);
    sky *= deep;
    // Light that already met one or more leaves reaches further in, and is greener.
    float soft = exp(-0.35 * (depth + far)) * (1.0 - 0.7 * sun);
    o.light = float4(sun, sky, soft, resolved);
    // Afar a grove shows part of its stems (place.rs, clone_keep): the others still shade it,
    // the crowns' feet most. A choice that brings the crowns to aspen_far.slang's canopy.
    if (uint(a.crown_r.w) == SP_ASPEN)
    {
        float afar = smoothstep(230.0, 700.0, length(ipos.xyz));
        o.light.x = lerp(sun, 0.6 * clear + 0.4 * sun, afar); // a merged leaf holds lit and shaded ones
        o.light.xyz *= lerp(1.0, 0.35 + 0.4 * saturate(1.6 * lp.z / a.crown_c.w - 0.6), afar);
    }

    // Colour of the tree, the bough and the leaf. Hue moves between blue-green and
    // yellow-green; a few leaves are yellowing or dead.
    float ht = h01(iseed ^ 0x51f3u), vt = h01(iseed ^ 0x9a21u);
    float hb = cell_hash(lp * 0.45, iseed + 5u) - 0.5;
    float hl = h01(id + 7u) - 0.5;
    float warm = (ht - 0.5) * 0.42 + hb * 0.25 + hl * 0.32 * resolved;
    // One genotype per grove: aspen stems share their hue.
    warm *= o.species < SP_ASPEN ? 1.0 : 0.45;
    float3 tint = float3(1.0 + warm, 1.0 + 0.25 * warm, 1.0 - 0.6 * warm) * (0.8 + 0.4 * vt) * (1.0 + 0.45 * hl * resolved + 0.2 * hb);
    if (o.species < SP_ASPEN && h01(id + 11u) < 0.018 * resolved)
        tint *= float3(2.3, 1.25, 0.8);
    // One autumn for every broadleaf (ADR 0130): clonal species by their clone's traits, the
    // others by the tree's own days, then the bough's (sunny outer boughs lead), then the leaf's.
    // Nothing here may differ between a leaf's corners (`clear` does): half a leaf falling is a streak.
    float elevation = frac(fr.leaf.w) * 10000.0 + ipos.z;
    LeafSeason season;
    if (o.species >= SP_ASPEN)
        season = season_leaf(o.species, iseed, h01(id + 29u), floor(fr.leaf.w), elevation);
    else
    {
        AutumnLeaf fall = autumn_leaf(autumn_kind(o.species), floor(fr.leaf.w), elevation, h01(iseed ^ 0x77c1u), h01(iseed ^ 0x1b56u),
                                      hb + 0.35 * exp(-depth) - 0.15, float3(h01(id + 29u), h01(id + 31u), h01(id + 37u)));
        season.fresh = float3(1.0, 1.0, 1.0);
        season.turned = twig ? 0.0 : fall.turned;
        season.refl = fall.refl;
        season.trans = fall.trans;
        season.on = fall.on;
    }
    tint *= lerp(season.fresh, float3(1.0, 1.0, 1.0), season.turned);
    // Afar a leaf stands for a piece of canopy, whose gold the satellite sees at 0.09 red, about
    // half of what these crowns give with the pigment of one leaf (aspen_far.slang). At 0.45 they
    // match it in shade but lose their yellow in the sun: between the two, by eye.
    float canopy = o.species < SP_ASPEN ? 1.0 : lerp(1.0, 0.62, smoothstep(230.0, 900.0, length(ipos.xyz)));
    o.fall_refl = float4(season.refl * canopy, season.turned);
    o.fall_trans = season.trans * canopy;
    if (!season.on && !twig)
        o.pos = float4(2.0, 2.0, 0.5, 1.0);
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

struct FsOut
{
    float4 shade : SV_Target0;
    float2 motion : SV_Target1;
};

[shader("fragment")]
FsOut leaves_fs(VOut i, bool front : SV_IsFrontFace)
{
    if (i.snow.y > 0.5)
    {
        FsOut twig;
        twig.shade = bare_twig(i);
        twig.motion = i.motion;
        return twig;
    }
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

    // Autumn colours are pigments in the blade: both sides show them.
    float turned = i.fall_refl.w;
    float3 refl = lerp(top ? s.refl.rgb : s.under.rgb, i.fall_refl.rgb, turned) * i.tint;
    float3 trans = lerp(s.trans.rgb, i.fall_trans, turned) * i.tint;
    // A leaf gives back at most 95% of the light it meets.
    float3 spare = min(0.95 / max(refl + trans, 0.95), 1.0);
    refl *= spare;
    trans *= spare;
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

    float back = saturate(-nl);
    if (i.species >= SP_ASPEN || i.species == 1u)
    {
        // Mountain species afar: a drawn leaf stands for dozens, of every tilt, that hide the
        // sky from each other. One tilt and an open sky made pale specks and grey crowns.
        float many = 1.0 - resolved;
        nls = lerp(nls, 0.30, 0.75 * many);
        back = lerp(back, 0.20, 0.75 * many);
        spec *= 1.0 - 0.8 * many;
        sheen *= 1.0 - 0.7 * many;
    }
    float3 direct = fr.sun_w.rgb * i.light.x * (refl * nls + trans * back + min(spec, 1.5));
    float3 around = refl * (0.62 + 0.38 * n.z) + trans * (0.62 - 0.38 * n.z);
    float3 sky = fr.sky_w.rgb * i.light.y * (around + 1.35 * sheen * (0.6 + 0.4 * n.z));
    float3 r = lerp(s.refl.rgb + s.trans.rgb, i.fall_refl.rgb + i.fall_trans, turned);
    float3 inner = fr.sun_w.rgb * saturate(fr.sun.z + 0.25) * i.light.z * r * r * 0.5;
    sky += ground_bounce(n) * refl * (0.25 + 0.75 * i.light.y) * 0.7;
    direct += inner;
    float3 sum = direct + sky;
    float3 y = float3(0.25, 0.6, 0.15);
    FsOut o;
    o.shade = float4(sum, 1.0 + saturate(dot(direct, y) / max(dot(sum, y), 1e-8)));
    o.motion = i.motion;
    return o;
}

// Near trees, where every leaf is drawn: the blade's outline, cut out of the kite.
[shader("fragment")]
FsOut leaves_near_fs(VOut i, bool front : SV_IsFrontFace)
{
    // Half width of the kite at t, and of a blade with a rounded base, full shoulders and a
    // short tip above its stalk.
    float t = i.blade.y, x = abs(i.blade.x);
    float kite = t < i.cut.y ? (t - i.cut.z) / (i.cut.y - i.cut.z) : (1.0 - t) / (1.0 - i.cut.y);
    float b = saturate((t - 0.15) / 0.85);
    float w = (i.cut.y - 0.15) / 0.85;
    float blade = b < w ? sqrt(saturate(b * (2.0 * w - b))) / w : 1.0 - pow((b - w) / (1.0 - w), 1.6);
    float outline = max(blade, t < 0.2 ? 0.03 : 0.0) / CUT_W;
    if (i.cut.x > 0.0 && x > lerp(kite + 0.02, outline, i.cut.x))
        discard;
    return leaves_fs(i, front);
}
