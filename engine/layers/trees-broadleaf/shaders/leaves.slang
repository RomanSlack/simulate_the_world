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
[[vk::binding(4, 0)]] StructuredBuffer<float4> light_tab;

#include "crown_light.slang"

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
    nointerpolation float4 fill_sun : FILL_SUN; // light off other leaves and the ground, leaf colour in: from the sun; w: 1 = from the table
    nointerpolation float4 fill_sky : FILL_SKY; // the same from the sky; w: 0.62 + 0.38 x up of the seen face
    nointerpolation uint species : SPECIES;
    nointerpolation uint twig : TWIG;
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
    VOut o;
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
    o.fall_refl = float4(season.refl, season.turned);
    o.fall_trans = season.trans;
    if (!season.on && !twig)
        o.pos = float4(2.0, 2.0, 0.5, 1.0);
    o.tint = twig ? float3(0.85 + 0.3 * h01(id)) : tint;
    o.fill_sun = 0.0;
    o.fill_sky = 0.0;
    if (light_tab[0].x > 0.0 && fr.leaf.y == 0.0)
    {
        // The place in the unit crown, and the leaf's seen face in the crown's own frame.
        float3 q0 = (lp - a.crown_c.xyz) / a.crown_r.xyz;
        float rho0 = max(length(q0), 1e-3);
        float3 rad = q0 / rho0;
        float3 outw = normalize(rad / a.crown_r.xyz);
        float3 se = normalize(yaw(-w, float2(irot.x, -irot.y)));
        float3 face = dot(n_now, se) >= 0.0 ? n_now : -n_now;
        bool over = dot(n_now, se) >= 0.0;
        // Straight sunlight: gaps the eye looks through let the sun in too.
        float3 eye_side = float3(se.x >= 0.0 ? dp.x : dn.x, se.y >= 0.0 ? dp.y : dn.y, se.z >= 0.0 ? dp.z : dn.z);
        float te = dot(eye_side, se * se) + ext / 0.7 * max(crown_path(a, lp, se) - 1.0, 0.0);
        float ts = depth + far / 0.7 * (1.0 - mapped);
        clear = crown_lit(ts, te, dot(se, sl));
        lit = smoothstep(-0.16, 0.16, clear - (0.08 + 0.84 * fleck));
        // Sun patches stay crisp while a patch (0.32 m) covers pixels, also where leaves are merged.
        float patch_px = 0.32 / (max(length(w), 0.3) * fr.sun.w);
        float crisp = max(resolved, light_tab[0].x > 2.5 ? smoothstep(0.7, 2.5, patch_px) : 0.0);
        o.light.x = lerp(clear, lit, 0.35 + 0.55 * crisp);
        // Light from elsewhere, by order.
        uint base = CL_CELLS + CL_STRIDE * iarch;
        float3 up = float3(0.0, 0.0, 1.0);
        float mu_sun = dot(rad, normalize(sl / a.crown_r.xyz));
        CrownField fs = crown_field(base, 2u, rho0, mu_sun, outw, sl);
        CrownField fk = crown_field(base + 80u, 3u, rho0, rad.z, outw, up);
        CrownField fg = crown_field(base + 80u, 3u, rho0, -rad.z, outw, -up);
        // Bunches and holes smaller than the cells: the leaf's own surroundings over their mean.
        float near = 0.44 * exp(-0.8 * dp.z) + 0.12 * (exp(-0.8 * dp.x) + exp(-0.8 * dn.x) + exp(-0.8 * dp.y) + exp(-0.8 * dn.y)) + 0.08 * exp(-0.8 * dn.z);
        near = clamp(near / fk.c.x, 0.3, 1.8);
        float3 mix_r = twig ? s.bark.rgb + 0.04 : lerp((over ? s.refl.rgb : s.under.rgb), season.refl, season.turned) * o.tint;
        float3 mix_t = twig ? float3(0.0) : lerp(s.trans.rgb, season.trans, season.turned) * o.tint;
        // What the other leaves of the crown scatter, their gloss (0.02) included.
        float3 wl = min(lerp(s.refl.rgb + s.trans.rgb, season.refl + season.trans, season.turned) + 0.02, 0.95);
        float3 rho_g = lerp(float3(.20, .17, .11), float3(.81, .84, .86), fr.sky_w.w);
        // The ground under and beside a crown lies half in its own shadow.
        float3 ground = rho_g * (mix_r * fg.on(face, wl) + mix_t * fg.on(-face, wl));
        float ground_lit = light_tab[0].x > 1.5 ? 0.45 : 0.75;
        o.fill_sun.rgb = near * fr.sun_w.rgb * (wl * (mix_r * fs.on(face, wl) + mix_t * fs.on(-face, wl)) + ground * (ground_lit * max(fr.sun.z, 0.0)));
        o.fill_sky.rgb = near * fr.sky_w.rgb * (mix_r * fk.on(face, wl) + mix_t * fk.on(-face, wl) + ground * 0.75);
        o.fill_sun.w = 1.0;
        o.fill_sky.w = 0.62 + 0.38 * face.z;
        // Gloss mirrors the sky that lies the other way, so it asks for that side of the crown.
        float3 mirror = 2.0 * dot(face, se) * face - se;
        o.light.y = min(near * fk.first(light_tab[0].x > 1.5 ? mirror : face), 1.0);
    }
    return o;
}

float3 ground_bounce(float3 n)
{
    float3 rho = lerp(float3(.20, .17, .11), float3(.81, .84, .86), fr.sky_w.w);
    return rho * (fr.sun_w.rgb * max(fr.sun.z, 0.0) + fr.sky_w.rgb) * (0.5 - 0.5 * n.z);
}

struct FsOut
{
    float4 shade : SV_Target0;
    float2 motion : SV_Target1;
};

[shader("fragment")]
FsOut leaves_fs(VOut i, bool front : SV_IsFrontFace)
{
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

    float3 direct = fr.sun_w.rgb * i.light.x * (refl * nls + trans * saturate(-nl) + min(spec, 1.5));
    if (i.fill_sun.w > 0.0)
    {
        // Table light (crown_light.slang). The fold of the blade turns the seen face a little.
        float fold = clamp((0.62 + 0.38 * n.z) / max(i.fill_sky.w, 0.2), 0.6, 1.5) * (1.0 + 0.1 * rib);
        float3 filled = i.fill_sun.rgb * fold;
        float3 open = fr.sky_w.rgb * (i.fill_sky.rgb / max(fr.sky_w.rgb, 1e-6) * fold + i.light.y * 1.35 * sheen);
        FsOut t;
        t.shade = float4(direct + filled + open, crown_shares(direct, filled, open));
        t.motion = i.motion;
        return t;
    }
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
