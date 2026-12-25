// trees_conifer.shoots (../src/shoots.rs, proposed ADR 0106): near conifers' twigs, needles,
// cones and lichen, pulled from 16 byte shoots and made in the vertex stage. Every element is
// one opaque quad turned to the eye about its own axis. Writes vis.depth and
// trees_broadleaf.surface (rgb shade in terrain's units, a = 1 + direct share), as
// broadleaf.slang does. No `continue` or `break` in loops (they hung the L40S).

#include "../../../plant-motion/shaders/sway.slang"

struct Frame
{
    float4x4 view_proj;
    float4 enu_e; // w: how far past the left and right edge (clip units) a shoot may start
    float4 enu_n; // w: past the upper and lower one
    float4 enu_u;
    float4 sun;   // xyz: direction (ENU); w: radians per pixel
    float4 sun_w;
    float4 sky_w; // w: snow-covered ground fraction
    float4 plant_snow;
    float4 wind_field[WIND_ROWS]; // layers/wind
    float4 misc;  // y: 1 the sun map exists; z: debug
};

struct Arch
{
    float4 corner; // xyz corner of the shoots' box, w its edge
    float4 crown;  // height, crown centre height, crown radius, species
};

struct Spec
{
    float4 refl;  // w: needle length (m)
    float4 under; // w: needle width (m)
    float4 trans; // w: needles per metre
    float4 bark;  // w: needle angle from the twig
    float4 twig;  // w: combing to the upper side
    float4 cone;  // w: 1 round needles
};

[[vk::binding(0, 0)]] ConstantBuffer<Frame> fr;
[[vk::binding(1, 0)]] StructuredBuffer<Arch> archs;
[[vk::binding(2, 0)]] StructuredBuffer<Spec> specs;
[[vk::binding(3, 0)]] StructuredBuffer<uint4> shoots;
// The wind at each tree's foot, this frame (xy) and the last (zw): `gusts_cs` below.
[[vk::binding(4, 0)]] StructuredBuffer<float4> gusts;

static const uint WOOD = 0, NEEDLE = 1, SPRAY = 2, SCALE = 3, LICHEN = 4;

struct VOut
{
    float4 pos : SV_Position;
    float3 n : NRM;     // upper side (needle, spray, scale) or toward the eye (wood)
    float3 side : SIDE; // across the quad
    float3 wp : WP;     // camera-relative ENU
    float2 uv : UV;     // x: across (-1, 1), y: along
    float4 light : LIGHT;                // sun past the crown, sky access, scattered, shoot's own sun
    nointerpolation float3 tint : TINT;
    nointerpolation uint kind : KIND;    // element | species << 4 | shoot kind << 8
    nointerpolation float2 wide : WIDE;  // width over the true one, width in pixels
    float2 motion : MOTION;              // NDC, this frame to the last (vis.motion)
};

struct FsOut
{
    float4 surface : SV_Target0;
    float2 motion : SV_Target1;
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
float3 ecef(float3 v) { return v.x * fr.enu_e.xyz + v.y * fr.enu_n.xyz + v.z * fr.enu_u.xyz; }

// Wind (layers/plant-motion), the same for wood, needles and their shadows, so they stay
// joined. Offset of the point `p` from the foot of tree `tree`, `tall` m high. prev: 1 in the
// last frame.
float3 sway(uint prev, float3 p, float tall, uint seed, uint tree)
{
    float4 rnd = float4(h01(seed), h01(seed + 1u), h01(seed + 2u), h01(seed + 3u));
    float4 air = gusts[tree];
    return tree_sway_in(fr.wind_field, prev, prev == 1u ? air.zw : air.xy, p, tall, rnd, true);
}
float vdc(uint i) { return float(reversebits(i)) * (1.0 / 4294967296.0); }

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

// Length factor of one shoot (x) and area factor of all (y) when `k` of `full` shoots are drawn.
// The last fifth of the drawn shoots grow in, so nothing pops. The band closes toward the full
// count, where every shoot has its own size (twin: trees-broadleaf leaves.slang).
float2 shoot_lod(float rank, float k, float full)
{
    float band = min(0.2 * k, full - k);
    return float2(saturate((k - rank) / max(band, 1e-3)), full / (k - band * 2.0 / 3.0));
}

// Length and width of a whole shoot's quad, `len` by `fan` when all are drawn: its area is
// len * fan * area * grow^2. It widens to a square first, then grows as one.
float2 spray_size(float len, float fan, float area, float grow)
{
    float all = len * fan * area * grow * grow;
    float l = max(max(len * grow, sqrt(all)), 1e-5);
    return float2(l, all / l);
}

// `one`: a shoot is a single element (chunk.z is 1); `caster`: for the sun map, only o.pos is set.
// Both are literals in the entry points below, so each gets its own short program.
[ForceInline]
VOut shoot_vertex(uint vid, float4 ipos, float2 irot, uint iseed, uint tree, uint4 chunk, float4 lod, bool one, bool caster)
{
    VOut o = (VOut)0;
    o.pos = float4(2.0, 2.0, 0.5, 1.0);
    uint quad = vid >> 2u;
    uint index = one ? quad : quad / chunk.z;
    uint sub = one ? 0u : quad % chunk.z;
    if (float(chunk.w + index) >= lod.y || index >= chunk.y)
        return o; // past this instance's shoots
    Arch a = archs[tree & 255u];
    uint species = uint(a.crown.w);
    Spec s = specs[species];
    uint corner = vid & 3u;
    bool gone = false;
    uint4 rec = shoots[chunk.x + index];
    float scale = ipos.w;

    float rank = float(chunk.w + index);
    float2 thinned = shoot_lod(rank, lod.y, lod.z);
    float grow = thinned.x, area = thinned.y;

    float3 lp = a.corner.xyz + a.corner.w * float3(float(rec.x & 65535u), float(rec.x >> 16u), float(rec.y & 65535u)) / 65535.0;
    float3 axis = unoct((rec.y >> 16u) & 255u, rec.y >> 24u);
    float3 u0 = normalize(cross(abs(axis.z) < 0.9 ? float3(0, 0, 1) : float3(1, 0, 0), axis));
    float3 v0 = cross(axis, u0);
    float roll = float(rec.z & 255u) * (6.2831853 / 256.0);
    float3 up = u0 * cos(roll) + v0 * sin(roll);
    float3 right = cross(axis, up);
    float len = float((rec.z >> 8u) & 255u) * 0.0006;
    uint kind = (rec.z >> 16u) & 15u;
    float radius = 0.0006 * pow(1.3, float((rec.z >> 20u) & 15u));
    uint id = hash(rec.z ^ rec.x * 2654435761u ^ iseed);
    bool leafy = kind <= 1u;

    // Everything below in the tree's yawed frame, metres.
    axis = yaw(axis, irot);
    up = yaw(up, irot);
    right = yaw(right, irot);
    float3 base = yaw(lp * scale, irot);
    // Shoots join end to end, so their length follows the tree's scale.
    float slen = len * scale;
    float3 eye = caster ? fr.sun.xyz : -normalize(ipos.xyz + base + axis * 0.5 * slen);
    if (!caster)
    {
        // Nothing of a shoot reaches further than 3 m from its still place, in any wind.
        float4 c = mul(fr.view_proj, float4(ecef(ipos.xyz + base), 1.0));
        if (any(abs(c.xy) - c.w > float2(fr.enu_e.w, fr.enu_n.w)))
            return o;
    }
    float dist = length(ipos.xyz + base);
    float px = dist * fr.sun.w;

    // The element's own axis, start, length, width.
    float3 e0 = base, ed = axis, n = up;
    float el = slen, ew = 2.0 * radius * sqrt(scale), taper = 1.0, truew = ew;
    uint element = WOOD;
    float inside = 1.0; // sun and sky reaching this element past its own shoot
    float2 inner = 1.0; // at its base, at its tip
    if (one)
    {
        // The whole shoot as one quad: its silhouette between the needles.
        if (leafy)
        {
            element = SPRAY;
            float nl = s.refl.w;
            float fan = 1.1 * nl + 0.002;
            el = slen + 0.55 * nl;
            float2 size = spray_size(el, fan, area, grow);
            el = size.x;
            ew = size.y;
            e0 = base + axis * (0.5 * slen) - axis * 0.5 * el;
            float tilt = (h01(id + 2u) - 0.5) * 1.5;
            n = normalize(up + right * tilt);
            taper = 0.55;
        }
        else
        {
            ew = max(ew, 0.0) * min(area, 6.0) * grow;
        }
        truew = ew;
    }
    else if (sub > 0u)
    {
        uint j = sub - 1u;
        uint total = chunk.z - 1u;
        uint r = hash(id ^ j * 1640531527u);
        float in_lod = saturate(lod.x - float(j));
        if (leafy)
        {
            element = NEEDLE;
            // Needles this shoot has, over needles drawn.
            float have = s.trans.w * len;
            float drawn = max(min(lod.x, float(total)) - 0.5, 1.0);
            float widen = max(have / drawn, 1.0);
            in_lod *= saturate(have - float(j));
            float t = frac(vdc(j + 1u) + 0.618 * float(id & 7u));
            float phi = float(j) * 2.399963 + 6.2831853 * h01(id + 1u);
            float2 cs = float2(cos(phi), sin(phi));
            // Combing: needles from below curve round to the upper side.
            float comb = s.twig.w;
            cs = normalize(float2(cs.x * (1.0 + 0.5 * comb), lerp(cs.y, abs(cs.y) * 0.9 + 0.18, comb * (0.55 + 0.45 * step(0.25, h01(r + 9u))))) + 1e-4);
            float3 radial = right * cs.x + up * cs.y;
            bool tip = kind == 1u;
            float open = s.bark.w * (0.82 + 0.36 * h01(r));
            // Needles close over the bud at the end of a twig.
            open *= tip ? lerp(1.0, 0.28, smoothstep(0.45, 1.0, t)) : 1.0;
            ed = normalize(axis * cos(open) + radial * sin(open) + 0.12 * (float3(h01(r + 1u), h01(r + 2u), h01(r + 3u)) - 0.5));
            el = s.refl.w * (0.72 + 0.42 * h01(r + 4u)) * (tip ? lerp(1.0, 0.72, t * t) : 1.0);
            e0 = base + axis * (t * slen) + radial * radius * 0.8;
            truew = s.under.w;
            ew = truew * widen * in_lod;
            taper = s.cone.w > 0.5 ? 0.45 : 0.72;
            // The upper side of a flat needle faces out and up.
            n = normalize(up * (0.55 + 0.45 * comb) + radial * 0.6 - ed * dot(up, ed) * 0.6);
            n = normalize(n - ed * dot(n, ed));
            // The shoot's own shade: sunlight and sky cross the needles between here and the
            // outside of the shoot, more at the needle's foot than at its tip.
            float3 toward = fr.sun.xyz;
            float side0 = dot(radial, toward);
            inner = float2(exp(-0.95 * (1.0 - 0.75 * side0)), exp(-0.55 * saturate(0.35 - side0)));
        }
        else if (kind == 4u)
        {
            // Cone: overlapping scales on a spindle.
            element = SCALE;
            float t = (float(j) + 0.5) / float(total);
            float phi = float(j) * 2.399963;
            float3 radial = right * cos(phi) + up * sin(phi);
            float R = 0.013 * pow(saturate(4.0 * t * (1.0 - 0.85 * t)), 0.55);
            float size = 0.085 / sqrt(float(total));
            ed = normalize(axis + radial * 0.55);
            e0 = base + axis * (t * len) + radial * R * 0.75 - ed * 0.4 * size;
            el = size * 1.25;
            ew = size * 1.15;
            taper = 0.75;
            truew = ew;
            n = normalize(radial + 0.25 * axis);
            inner = float2(0.35, 1.0);
            gone = gone || j >= uint(lod.x * 3.0 + 6.0);
        }
        else
        {
            // Dead wood: a few broken side twigs, and lichen on some boughs.
            float host = cell_hash(lp * scale * 1.7, iseed + 31u);
            bool lichen = kind == 3u && host < 0.42 && j >= 3u;
            element = lichen ? LICHEN : WOOD;
            float t = h01(r);
            float phi = 6.2831853 * h01(r + 1u);
            float3 radial = right * cos(phi) + up * sin(phi);
            uint many = lichen ? uint(26.0 * (1.0 - host / 0.42) * h01(id + 5u) + 3.0) : (kind == 3u ? 2u : 0u);
            ed = lichen ? normalize(radial * 0.7 + float3(0, 0, -0.9) + 0.8 * (float3(h01(r + 2u), h01(r + 3u), h01(r + 4u)) - 0.5))
                        : normalize(axis * 0.6 + radial);
            el = lichen ? 0.006 + 0.022 * h01(r + 5u) * h01(r + 6u) : 0.008 + 0.022 * h01(r + 5u);
            truew = lichen ? 0.0007 : 0.0011;
            float widen = lichen ? max(float(many) / max(min(lod.x, float(many)), 1.0), 1.0) : 1.0;
            ew = truew * widen * in_lod;
            e0 = base + axis * (t * slen) + radial * radius * 0.7;
            taper = 0.4;
            n = radial;
            gone = gone || j >= many;
        }
        gone = gone || in_lod <= 0.0;
    }
    else
    {
        // Twigs under half a pixel keep half a pixel (they carry the bough's line).
        taper = 0.9;
        gone = gone || kind == 4u;
    }

    if (gone)
        return o;

    // The quad: along ed, turned to the eye. A flat needle seen edge on is thin.
    float3 side = cross(ed, eye);
    float sl = length(side);
    side = sl > 1e-3 ? side / sl : right;
    if (element == NEEDLE && s.cone.w < 0.5)
        ew *= lerp(0.45, 1.0, abs(dot(n, eye)));
    if (element == SPRAY)
        ew *= lerp(0.62, 1.0, abs(dot(n, eye)));
    if (element == SCALE)
    {
        side = normalize(cross(ed, n));
    }
    float minw = caster ? 0.0 : (element == WOOD && sub == 0u ? 0.55 * px : 0.0);
    float w = max(ew, minw);
    float t = corner >= 2u ? 1.0 : 0.0;
    float x = (corner == 1u || corner == 2u) ? 1.0 : -1.0;
    if (one)
    {
        // Elements of a few pixels are one triangle (corners 0 to 2) with the quad's area and
        // centre: a quarter fewer vertices, half the triangles.
        e0 += ed * ((0.5 - (1.0 - taper) / (6.0 * (1.0 + taper)) - 0.4) * el);
        el *= 1.2;
        w *= (1.0 + taper) / 1.2;
        x = corner == 2u ? 0.0 : x;
    }
    float3 local = e0 + ed * (t * el) + side * (0.5 * w * x * (t > 0.5 ? taper : 1.0));
    // Needles bend a little toward the light.
    float3 pw = local + ipos.xyz;

    float tall = a.crown.x * scale;
    pw += sway(0u, local, tall, iseed, tree >> 8u);
    float3 e = ecef(pw);
    o.pos = mul(fr.view_proj, float4(e, 1.0));
    if (caster)
        return o;
    o.motion = object_motion(fr.view_proj, e, ecef(local + ipos.xyz + sway(1u, local, tall, iseed, tree >> 8u)));
    o.wp = pw;
    o.uv = float2(x, t);
    o.side = side;
    o.n = element == WOOD || element == LICHEN ? normalize(cross(side, ed) * (dot(cross(side, ed), eye) < 0.0 ? -1.0 : 1.0)) : n;
    o.kind = element | species << 4u | kind << 8u;
    o.wide = float2(w / max(truew, 1e-5), w / max(px, 1e-6));

    // Optical depth of the crown toward the sun and the sky, from the six stored axes.
    float3 dp = float3(float(rec.w & 31u), float((rec.w >> 10u) & 31u), float((rec.w >> 20u) & 31u)) / 8.0;
    float3 dn = float3(float((rec.w >> 5u) & 31u), float((rec.w >> 15u) & 31u), float((rec.w >> 25u) & 31u)) / 8.0;
    dp *= scale;
    dn *= scale;
    float3 l = yaw(fr.sun.xyz, float2(irot.x, -irot.y));
    float3 toward2 = float3(l.x >= 0.0 ? dp.x : dn.x, l.y >= 0.0 ? dp.y : dn.y, l.z >= 0.0 ? dp.z : dn.z);
    float depth = dot(toward2, l * l);
    // The sun map holds the blockers more than half a metre away within its range.
    float away = length(cross(e, fr.sun.x * fr.enu_e.xyz + fr.sun.y * fr.enu_n.xyz + fr.sun.z * fr.enu_u.xyz));
    float mapped = fr.misc.y * (1.0 - smoothstep(205.0, 250.0, away));
    float clear = exp(-depth * lerp(1.0, 0.30, mapped));
    // Flecks: whole twigs are lit or shaded.
    float fleck = 0.6 * cell_hash(lp * scale * 6.0, iseed) + 0.4 * h01(id + 3u);
    float crisp = saturate(1.5 - px * 60.0);
    float lit = smoothstep(-0.18, 0.18, clear - (0.08 + 0.84 * fleck));
    float sun = lerp(clear, lit, 0.35 + 0.55 * crisp);
    float sky = 0.42 * exp(-0.8 * dp.z)
              + 0.125 * (exp(-0.8 * dp.x) + exp(-0.8 * dn.x) + exp(-0.8 * dp.y) + exp(-0.8 * dn.y))
              + 0.08 * exp(-0.8 * dn.z);
    float soft = exp(-0.4 * depth) * (1.0 - 0.7 * sun);
    o.light = float4(sun, sky, soft, t > 0.5 ? inner.y : inner.x);

    // Colour of the tree, the bough, the shoot. The newest shoots are paler and yellower.
    float ht = h01(iseed ^ 0x51f3u) - 0.5, vt = h01(iseed ^ 0x9a21u);
    float hb = cell_hash(lp * 0.7, iseed + 5u) - 0.5;
    float hl = h01(id + 7u) - 0.5;
    float fresh = kind == 1u ? 0.30 : 0.0;
    float warm = ht * 0.34 + hb * 0.22 + hl * 0.22 + fresh;
    float3 tint = float3(1.0 + warm, 1.0 + 0.45 * warm, 1.0 - 0.45 * warm) * (0.84 + 0.32 * vt) * (1.0 + 0.3 * hl + 0.25 * hb);
    if (element == NEEDLE)
    {
        uint r = hash(id ^ sub * 7919u);
        tint *= 0.86 + 0.28 * h01(r);
        // A few old needles have turned before they fall.
        if (h01(r + 1u) < (kind == 0u ? 0.02 : 0.004))
            tint *= float3(3.4, 1.35, 0.7);
    }
    else if (element != SPRAY)
        tint = 0.8 + 0.4 * h01(id + 13u);
    o.tint = tint;
    return o;
}

#define INSTANCE [[vk::location(0)]] float4 ipos, [[vk::location(1)]] float2 irot, [[vk::location(2)]] uint iseed, [[vk::location(3)]] uint tree
#define PART [[vk::location(4)]] uint4 chunk, [[vk::location(5)]] float4 lod

[shader("vertex")]
VOut shoots_vs(uint vid : SV_VulkanVertexID, INSTANCE, PART)
{
    return shoot_vertex(vid, ipos, irot, iseed, tree, chunk, lod, false, false);
}

[shader("vertex")]
VOut sprays_vs(uint vid : SV_VulkanVertexID, INSTANCE, PART)
{
    return shoot_vertex(vid, ipos, irot, iseed, tree, chunk, lod, true, false);
}

[shader("vertex")]
float4 sprays_sun_vs(uint vid : SV_VulkanVertexID, INSTANCE, PART) : SV_Position
{
    return shoot_vertex(vid, ipos, irot, iseed, tree, chunk, lod, true, true).pos;
}

float3 ground_bounce(float3 n)
{
    // Needle litter and shade plants under a stand.
    float3 rho = lerp(float3(.075, .060, .035), float3(.81, .84, .86), fr.sky_w.w);
    return rho * (fr.sun_w.rgb * max(fr.sun.z, 0.0) + fr.sky_w.rgb) * (0.5 - 0.5 * n.z);
}

float schlick(float c) { float m = saturate(1.0 - c); float m2 = m * m; return 0.04 + 0.96 * m2 * m2 * m; }

[shader("fragment")]
FsOut shoots_fs(VOut i)
{
    uint element = i.kind & 15u;
    Spec s = specs[(i.kind >> 4u) & 15u];
    uint kind = i.kind >> 8u;
    float3 v = -normalize(i.wp);
    float3 l = fr.sun.xyz;
    float x = i.uv.x;
    float near = saturate(i.wide.y * 0.5 - 0.6); // detail across an element of a few pixels
    float3 n = normalize(i.n);
    float3 side = normalize(i.side);
    float3 rho, tau = 0.0;
    float rough = 0.6, gloss = 1.0;
    float wrap = 0.0;
    if (element == NEEDLE || element == SPRAY)
    {
        bool top = dot(n, v) >= 0.0;
        rho = (top ? s.refl.rgb : s.under.rgb) * i.tint;
        tau = s.trans.rgb * i.tint;
        n = top ? n : -n;
        if (s.cone.w > 0.5)
        {
            // Four-sided needle: two faces show, each with a pale line of stomata.
            float3 f = normalize(cross(side, cross(v, side)));
            float3 nf = normalize(f + side * (x > 0.0 ? 0.85 : -0.85));
            n = normalize(lerp(n, nf, element == NEEDLE ? lerp(0.45, 1.0, near) : 0.2));
            rho *= 1.0 + near * 0.9 * (1.0 - smoothstep(0.06, 0.16, abs(abs(x) - 0.5)));
        }
        else if (element == NEEDLE)
        {
            // Flat needle: a groove along the upper side, two white bands below.
            float groove = 1.0 - smoothstep(0.0, 0.22, abs(x));
            if (top)
                rho *= 1.0 - 0.28 * near * groove;
            else
                rho = lerp(rho, float3(0.14, 0.17, 0.155), 0.8 * near * (1.0 - smoothstep(0.14, 0.24, abs(abs(x) - 0.48))));
            n = normalize(n + side * (near * 0.55 * (top ? x * abs(x) - sign(x) * 0.5 * groove : x)));
        }
        rough = element == NEEDLE ? 0.38 : 0.62;
        gloss = element == NEEDLE ? 1.0 : 0.6;
        // Yellow base and brown tip of the needle.
        if (element == NEEDLE)
            rho *= lerp(float3(1.25, 1.12, 0.9), 1.0, smoothstep(0.0, 0.25, i.uv.y));
        else
            wrap = 0.35;
    }
    else if (element == SCALE)
    {
        n = dot(n, v) < 0.0 ? -n : n;
        rho = s.cone.rgb * i.tint * lerp(0.55, 1.25, i.uv.y) * (1.0 - 0.35 * x * x);
        rough = 0.6;
    }
    else
    {
        // Round wood.
        n = normalize(n * sqrt(saturate(1.0 - 0.9 * x * x)) + side * (0.95 * x));
        rho = kind == 1u ? s.twig.rgb : (kind == 0u ? lerp(s.twig.rgb, s.bark.rgb, 0.4) : (kind == 3u ? lerp(s.bark.rgb, float3(0.20, 0.19, 0.175), 0.7) : s.bark.rgb));
        rho *= i.tint * (1.0 - 0.25 * near * frac(i.uv.y * 9.0 + x));
        if (element == LICHEN)
        {
            rho = float3(0.21, 0.245, 0.15) * i.tint;
            tau = rho * 0.5;
        }
        rough = 0.8;
        gloss = 0.4;
    }

    float nl = dot(n, l);
    float nls = saturate((nl + wrap) / ((1.0 + wrap) * (1.0 + wrap)));
    float own = i.light.w;
    float3 h = normalize(l + v);
    // Highlight of a long thin cylinder (needles and twigs glint along a line).
    float a2 = rough * rough;
    float nh = saturate(dot(n, h));
    float den = nh * nh * (a2 - 1.0) + 1.0;
    float spec = gloss * 0.13 * a2 * schlick(dot(h, v)) / (den * den * lerp(saturate(dot(n, v)), 1.0, 0.5 * rough) * lerp(saturate(nl), 1.0, 0.5 * rough) + 1e-3);
    float3 direct = fr.sun_w.rgb * i.light.x * own * (rho * nls + tau * saturate(-nl + 0.2 * wrap) + min(spec, 0.10) * saturate(nl));
    float open = i.light.y * (0.45 + 0.55 * own);
    float3 around = rho * (0.62 + 0.38 * n.z) + tau * (0.62 - 0.38 * n.z);
    float sheen = gloss * 0.016 * (1.0 + 2.0 * pow(1.0 - saturate(dot(n, v)), 3.0));
    float3 sky = fr.sky_w.rgb * open * (around + sheen * (0.6 + 0.4 * n.z));
    sky += ground_bounce(n) * rho * (0.2 + 0.8 * i.light.y);
    // Light that already met needles: greener, reaches further in.
    float3 w = s.refl.rgb + s.trans.rgb;
    direct += fr.sun_w.rgb * saturate(fr.sun.z + 0.25) * i.light.z * w * rho * 0.35 * (0.4 + 0.6 * own);
    if (fr.plant_snow.x > 0.0 && element != SCALE)
    {
        // Snow held on the upper sides, blown off the windward ones.
        float speed = length(fr.plant_snow.yz);
        float hold = fr.plant_snow.x * (1.0 - smoothstep(1.0, 10.0, speed) * 0.6) * (1.0 - 0.7 * fr.plant_snow.w);
        float cap = smoothstep(0.25, 0.75, hold * (0.55 + 0.6 * abs(n.z)) * (0.35 + 0.65 * i.light.y) + 0.1 * (i.tint.y - 1.0));
        float3 white = float3(.83, .89, .95);
        direct = lerp(direct, fr.sun_w.rgb * i.light.x * white * saturate(0.35 * l.z + 0.65 * abs(nl)), cap);
        sky = lerp(sky, fr.sky_w.rgb * white * (0.25 + 0.75 * i.light.y) * 0.85, cap);
    }
    float3 sum = direct + sky;
    float3 y = float3(0.25, 0.6, 0.15);
    FsOut o;
    o.surface = float4(sum, 1.0 + saturate(dot(direct, y) / max(dot(sum, y), 1e-8)));
    o.motion = i.motion;
    return o;
}

// ---- wood: stem, roots and boughs ----

struct WOut
{
    float4 pos : SV_Position;
    float3 n : NRM;
    float3 t : TAN;    // round the stem
    float3 wp : WP;
    float2 uv : UV;    // turns round the stem, metres along it
    float2 size : SIZE; // radius here (m), height above ground (m)
    nointerpolation uint seed : SEED;
    nointerpolation uint arch : ARCH;
    nointerpolation float foot : FOOT; // radius where the stem or bough starts (m)
    float2 motion : MOTION;
};

[shader("vertex")]
WOut wood_vs(INSTANCE, [[vk::location(6)]] float3 pos, [[vk::location(7)]] float3 nrm,
             [[vk::location(8)]] float2 uv, [[vk::location(9)]] uint meta)
{
    WOut o;
    float scale = ipos.w;
    float3 local = yaw(pos * scale, irot);
    float tall = archs[tree & 255u].crown.x * scale;
    float3 pw = local + ipos.xyz + sway(0u, local, tall, iseed, tree >> 8u);
    float3 e = ecef(pw);
    o.motion = object_motion(fr.view_proj, e, ecef(local + ipos.xyz + sway(1u, local, tall, iseed, tree >> 8u)));
    o.pos = mul(fr.view_proj, float4(e, 1.0));
    o.wp = pw;
    o.n = yaw(nrm, irot);
    // The tube's seam frame: round = along x normal, the axis near enough up for a stem and
    // taken from the screen for boughs in the fragment stage.
    o.t = 0.0;
    o.uv = float2(uv.x, uv.y * scale);
    o.size = float2(float(meta & 0xffffu) * 0.001 * scale, pos.z * scale);
    o.foot = max(float(meta >> 16u) * 0.001 * scale, 0.004);
    o.seed = iseed;
    o.arch = tree & 255u;
    return o;
}

[shader("vertex")]
float4 wood_sun_vs(INSTANCE, [[vk::location(6)]] float3 pos) : SV_Position
{
    float3 local = yaw(pos * ipos.w, irot);
    float3 pw = local + ipos.xyz + sway(0u, local, archs[tree & 255u].crown.x * ipos.w, iseed, tree >> 8u);
    return mul(fr.view_proj, float4(ecef(pw), 1.0));
}

// ---- the wind at each tree's foot, once a frame instead of once a vertex ----

[[vk::binding(5, 0)]] StructuredBuffer<float4> feet; // camera-relative ENU
[[vk::binding(6, 0)]] RWStructuredBuffer<float4> gusts_out;

[shader("compute")]
[numthreads(64, 1, 1)]
void gusts_cs(uint3 id : SV_DispatchThreadID)
{
    gusts_out[id.x] = wind_pair(fr.wind_field, ecef(feet[id.x].xyz), 0.9);
}

float vnoise(float2 p, int wrap, uint seed)
{
    int2 c = int2(floor(p));
    float2 f = frac(p);
    f = f * f * (3.0 - 2.0 * f);
    float4 v;
    [unroll] for (int k = 0; k < 4; ++k)
    {
        int2 q = c + int2(k & 1, k >> 1);
        v[k] = h01(uint(((q.x % wrap) + wrap) % wrap) * 73856093u ^ uint(q.y) * 19349663u ^ seed);
    }
    return lerp(lerp(v.x, v.y, f.x), lerp(v.z, v.w, f.x), f.y) * 2.0 - 1.0;
}

// Overlapping flakes: the topmost of the nine neighbours that covers the point. x: its rank
// (below 0: none), y: distance inside its ragged edge (cells), z: place up the flake (cells).
float3 flakes(float2 p, int wrap, uint seed, float rag)
{
    int2 c = int2(floor(p));
    float2 f = frac(p);
    float3 best = float3(-1.0, 0.0, 0.0);
    [unroll] for (int y = -1; y <= 1; ++y)
    [unroll] for (int x = -1; x <= 1; ++x)
    {
        int2 q = c + int2(x, y);
        uint h = hash(uint(((q.x % wrap) + wrap) % wrap) * 73856093u ^ uint(q.y) * 19349663u ^ seed);
        float2 o = f - float2(x, y) - 0.5 - 0.7 * (float2(h & 1023u, (h >> 10u) & 1023u) / 1023.0 - 0.5);
        float inside = 0.62 + 0.25 * float((h >> 20u) & 63u) / 63.0 - length(o) - rag;
        float rank = float(h >> 26u) / 63.0;
        if (inside > 0.0 && rank > best.x)
            best = float3(rank, inside, o.y);
    }
    return best;
}

struct Bark
{
    float h;     // relief (m)
    float crack; // 0 skin, 1 crack floor
    float tone;  // brightness of the skin
    float red;   // inner bark laid open where a flake or chip has gone
};

static const float3 BARK_SKIN[5] = { float3(0.158, 0.138, 0.117), float3(0.160, 0.150, 0.132), float3(0.172, 0.165, 0.148), float3(0.132, 0.107, 0.094), float3(0.170, 0.150, 0.130) };
static const float3 BARK_RED[5] = { float3(0.120, 0.073, 0.049), float3(0.130, 0.095, 0.068), float3(0.115, 0.095, 0.075), float3(0.165, 0.092, 0.062), float3(0.150, 0.125, 0.100) };
static const float3 BARK_DEEP[5] = { float3(0.046, 0.030, 0.021), float3(0.062, 0.047, 0.036), float3(0.070, 0.051, 0.038), float3(0.056, 0.036, 0.029), float3(0.050, 0.043, 0.036) };
// Means of the patterns below, for bark too far away to draw.
static const float4 BARK_FAR = float4(0.0, 0.14, 0.97, 0.14);

int around(float girth, float size) { return max(int(girth / size + 0.5), 3); }

// Bark relief at (turns, metres along) on a stem of radius r. The number of cells round the
// stem comes from the radius at its foot `r0`, so bark stretches up the stem without seams.
// `coarse`: only what the relief march and the shadow need. Prototyped against photographs:
// Douglas fir has corky ridges between crossing furrows, skinned with ragged flakes; spruce has
// thin round scales; fir and all young wood a smooth skin with resin blisters and lenticels.
Bark bark_at(float2 uv, float r, float r0, float height, uint species, uint seed, float fp, bool coarse)
{
    Bark b;
    float girth = 6.2831853 * r0;
    float x = uv.x, y = uv.y;
    float fine_k = 1.0 - smoothstep(0.0012, 0.005, fp), grain_k = 1.0 - smoothstep(0.0005, 0.0018, fp);
    int nw = around(girth, 0.11), nm = around(girth, 0.03), nf = around(girth, 0.007), ng = around(girth, 0.0025);
    float wide = vnoise(float2(x * nw, y / 0.25), nw, seed + 5u);
    float mid = vnoise(float2(x * nm, y / 0.05), nm, seed + 7u);
    float fine = coarse || fine_k <= 0.0 ? 0.0 : fine_k * vnoise(float2(x * nf, y / 0.012), nf, seed + 11u);
    float grain = coarse || grain_k <= 0.0 ? 0.0 : grain_k * vnoise(float2(x * ng, y / 0.006), ng, seed + 13u);
    if (species == 4u)
    {
        // Bare wood: grain checks running along the stem, twisting a little.
        float xt = x + 0.05 * y;
        int n = 2 * max(int(girth / 0.10), 3); // even: half of it also closes round the stem
        float w = vnoise(float2(xt * n, y * 0.8), n, seed) + 0.35 * vnoise(float2(xt * n * 3, y * 2.3), n * 3, seed + 2u);
        float open = smoothstep(-0.1, 0.7, vnoise(float2(xt * n * 0.5, y * 0.6), n / 2, seed + 9u) + 0.2);
        float gap = smoothstep(0.0, 0.10, abs(w));
        float fib = vnoise(float2(xt * n * 11, y * 4.0), n * 11, seed + 4u);
        b.h = 0.007 * lerp(1.0, gap, open) + 0.0012 * fib * fine_k + 0.0003 * grain;
        b.crack = open * (1.0 - gap);
        b.tone = 1.0 + 0.19 * fib;
        b.red = 0.0;
        return b;
    }
    if (species == 3u)
    {
        // Thin loose scales, smaller on limbs.
        float size = lerp(0.012, 0.026, smoothstep(0.02, 0.10, r0));
        int n = around(girth, size), n2 = 2 * n;
        float rag = 0.16 * mid + 0.13 * fine + 0.06 * grain;
        float3 p = flakes(float2(x * n + 0.15 * mid, y / (1.3 * size)), n, seed + 3u, rag);
        float cov = step(0.0, p.x);
        float a = cov * smoothstep(0.0, 0.07 + 0.5 * fp / size, p.y);
        float k = size / 0.026;
        b.h = k * (a * (0.0012 + 0.0035 * max(p.x, 0.0) + 0.0026 * saturate(0.5 - p.z)) + 0.002 * wide);
        b.crack = 0.75 * (cov - a) + 0.9 * (1.0 - cov);
        b.tone = 0.72 + 0.55 * (cov > 0.5 ? p.x : 0.3) + 0.12 * mid + 0.14 * grain;
        b.red = 0.55 * a * step(p.x, 0.13);
        if (!coarse && fine_k > 0.0)
        {
            float3 q = flakes(float2(x * n2, (y + 0.01) / (0.65 * size)), n2, seed + 9u, 1.2 * rag);
            float a2 = q.x < 0.0 ? 0.0 : smoothstep(0.0, 0.10, q.y);
            b.h += k * 0.0014 * max(q.x, 0.0) * a2 * fine_k + 0.0009 * fine + 0.0004 * grain;
            b.crack = saturate(b.crack + 0.25 * (1.0 - a2) * fine_k);
        }
        return b;
    }
    // Skin of the firs and of young wood.
    float corky = species == 0u ? smoothstep(0.045, 0.10, r) : (species == 1u ? smoothstep(0.09, 0.17, r) : 0.0);
    b.h = 0.0;
    b.crack = 0.0;
    b.tone = 1.0;
    b.red = 0.0;
    if (corky < 1.0)
    {
        float k = smoothstep(0.004, 0.05, r0);
        int n = around(girth, 0.040);
        float2 p = float2(x * n + 0.15 * mid, (y + 0.004 * wide) / 0.030);
        int2 c = int2(floor(p));
        float blister = 0.0;
        [unroll] for (int j = -1; j <= 1; ++j)
        [unroll] for (int i = -1; i <= 1; ++i)
        {
            int2 q = c + int2(i, j);
            uint h = hash(uint(((q.x % n) + n) % n) * 73856093u ^ uint(q.y) * 19349663u ^ seed + 51u);
            float3 u = float3(h & 255u, (h >> 8u) & 255u, (h >> 16u) & 255u) / 255.0;
            float2 o = (p - float2(q) - 0.5 - 0.7 * (u.xy - 0.5)) / float2(0.28 + 0.5 * u.z, 0.18 + 0.22 * u.z);
            blister = max(blister, (h >> 24u) > 158u ? sqrt(saturate(1.0 - dot(o, o))) * (0.4 + 0.6 * u.z) : 0.0);
        }
        float lens = 0.0;
        if (!coarse && fine_k > 0.0)
        {
            int nl = around(girth, 0.012);
            lens = fine_k * smoothstep(0.66, 0.78, vnoise(float2(x * nl, y / 0.0036), nl, seed + 61u) + 0.35 * mid);
        }
        // An old fir's foot cracks.
        int n1 = around(girth, 0.085), n2 = around(girth, 0.17);
        float split = species == 2u ? smoothstep(0.05, 0.10, r) * saturate(1.0 + 0.8 * wide - 0.55 * height) : 0.0;
        float line = x * n1 + 0.75 * vnoise(float2(x * n2, y / 0.30), n2, seed + 1u) + 0.14 * mid + 0.05 * fine;
        float ridge = 1.0 - split * (1.0 - smoothstep(0.25, 1.0, abs(line - floor(line + 0.5)) * 0.085 / max(0.008 * saturate(0.5 + 1.1 * wide), 4e-4)));
        b.h = k * (0.0032 * blister + 0.0018 * mid - 0.0006 * lens) + 0.0045 * (ridge - 1.0) + 0.0045 + 0.0006 * fine + 0.0003 * grain;
        b.crack = 1.0 - ridge;
        b.tone = 0.92 + 0.18 * wide + 0.12 * mid + 0.10 * grain + 0.12 * blister - 0.35 * lens;
        // Limbs thicker than a finger are rough: short checks along them and rings where bark
        // of one year's growth meets the next.
        float limb = (species == 2u ? 0.5 : 1.0) * smoothstep(0.005, 0.014, r) * (1.0 - smoothstep(0.05, 0.10, r));
        if (!coarse && limb * fine_k > 0.0)
        {
            int nk = around(girth, 0.011), nj = around(girth, 0.022);
            float check = vnoise(float2(x * nk + 0.4 * fine, y / 0.045), nk, seed + 71u);
            float ring = vnoise(float2(x * nj, y / 0.010), nj, seed + 73u) + 0.4 * mid;
            float gap = limb * fine_k * saturate(1.0 - 7.0 * abs(check + 0.1 * grain)) * smoothstep(-0.3, 0.3, wide + 0.5 * mid);
            float cut = limb * fine_k * smoothstep(0.45, 0.62, ring);
            b.h -= 0.0016 * gap + 0.0008 * cut;
            b.crack = saturate(b.crack + 0.9 * gap + 0.45 * cut);
            b.tone += limb * (0.22 * mid + 0.16 * fine);
            b.red += 0.35 * limb * smoothstep(0.1, 0.5, mid);
        }
    }
    if (corky > 0.0)
    {
        // Furrows: two families of lines that wander round the stem and cross, so the ridges
        // fork and close like lattice work. Each line narrows to nothing in places.
        int n1 = around(girth, 0.085), n2 = around(girth, 0.120), m1 = around(girth, 0.17), m2 = around(girth, 0.24);
        float l1 = x * n1 + 0.75 * vnoise(float2(x * m1, y / 0.30), m1, seed + 1u) + 0.14 * mid + 0.05 * fine;
        float l2 = x * n2 + 0.5 + 1.05 * vnoise(float2(x * m2, y / 0.24), m2, seed + 2u) + 0.12 * mid + 0.04 * fine;
        float w1 = 0.0125 * clamp(0.50 + 1.1 * vnoise(float2(x * n1, y / 0.16), n1, seed + 3u), 0.0, 1.2);
        float w2 = 0.0095 * clamp(0.25 + 1.2 * vnoise(float2(x * n2, y / 0.13), n2, seed + 4u), 0.0, 1.2);
        float ridge = min(smoothstep(0.25, 1.0, abs(l1 - floor(l1 + 0.5)) * 0.085 / max(w1, 4e-4)),
                          smoothstep(0.25, 1.0, abs(l2 - floor(l2 + 0.5)) * 0.120 / max(w2, 4e-4)));
        int nb = around(girth, 0.040);
        float rag = 0.24 * mid + 0.20 * fine + 0.09 * grain;
        float3 p = flakes(float2(x * nb + 0.25 * wide, (y + 0.02 * mid) / 0.085), nb, seed + 23u, rag);
        float cov = step(0.0, p.x);
        float a = cov * smoothstep(0.0, 0.06 + 12.0 * fp, p.y);
        Bark o;
        o.h = 0.016 * ridge * (0.85 + 0.3 * wide) + ridge * a * (0.0015 + 0.0050 * max(p.x, 0.0) + 0.0050 * saturate(0.4 + p.z));
        o.crack = 1.05 * (1.0 - ridge) + ridge * (0.75 * (cov - a) + 0.55 * (1.0 - cov));
        o.tone = 0.78 + 0.42 * (cov > 0.5 ? p.x : 0.2) + 0.14 * mid + 0.14 * grain;
        o.red = 0.5 * (1.0 - cov);
        if (!coarse && fine_k > 0.0)
        {
            int ns = around(girth, 0.014), nc = around(girth, 0.0036), nd = around(girth, 0.02);
            float3 q = flakes(float2(x * ns + 0.21 * mid, y / 0.034), ns, seed + 29u, rag);
            float a2 = q.x < 0.0 ? 0.0 : smoothstep(0.0, 0.10, q.y);
            float chip = smoothstep(0.45, 0.55, vnoise(float2(x * nc + 0.5 * fine, y / 0.012), nc, seed + 31u) + 0.45 * vnoise(float2(x * nd, y / 0.04), nd, seed + 32u) + 0.15 * grain);
            o.h += fine_k * ridge * (0.0022 * max(q.x, 0.0) * a2 - 0.0008 * chip) + 0.0012 * fine + 0.0005 * grain;
            o.crack += fine_k * ridge * 0.28 * (1.0 - a2);
            o.tone += fine_k * 0.16 * (max(q.x, 0.0) - 0.5);
            o.red += fine_k * (0.55 * chip + 0.6 * a2 * step(q.x, 0.22));
        }
        float shallow = species == 0u ? 1.0 : 0.7;
        b.h = lerp(b.h, o.h * shallow, corky);
        b.crack = lerp(b.crack, saturate(o.crack), corky);
        b.tone = lerp(b.tone, o.tone, corky);
        b.red = lerp(b.red, saturate(o.red), corky);
    }
    return b;
}

[shader("fragment")]
FsOut wood_fs(WOut i)
{
    Arch a = archs[i.arch];
    uint species = uint(a.crown.w);
    float3 v = -normalize(i.wp);
    float3 l = fr.sun.xyz;
    float3 ng = normalize(i.n);
    float3 dx = ddx(i.wp), dy = ddy(i.wp);
    float2 ux = ddx(i.uv), uy = ddy(i.uv);
    float fp = max(length(dx), length(dy));
    fp = min(fp, 4.0 * min(length(dx), length(dy)) + 1e-5);
    float r = max(i.size.x, 0.004);
    float girth = 6.2831853 * r;
    // Surface frame along the bark coordinates.
    float det = ux.x * uy.y - ux.y * uy.x;
    float3 along = abs(det) > 1e-14 ? (dy * ux.x - dx * uy.x) / det : float3(0, 0, 1);
    along = normalize(along - ng * dot(along, ng) + 1e-6);
    float3 round = normalize(cross(along, ng));
    float du = abs(det) > 1e-14 ? dot(dx * uy.y - dy * ux.y, round) / det : 1.0;
    round *= du < 0.0 ? -1.0 : 1.0;
    float2 uv = i.uv + float2(0.0, h01(i.seed) * 7.0);
    uint seed = hash(i.seed + uint(i.size.x > 0.05));
    Bark b;
    float3 n = ng;
    float ao = 1.0, shade = 1.0;
    float detail = 1.0 - smoothstep(0.012, 0.035, fp);
    if (detail > 0.0)
    {
        // Relief: step the view ray into the bark, then take the slope there.
        float depth_max = species == 0u ? 0.028 : (species == 1u ? 0.020 : 0.010);
        float2 vt = float2(dot(v, round) / girth, dot(v, along)) / max(dot(v, ng), 0.35);
        float2 hit = uv;
        if (fp < 0.004 && r > 0.05)
        {
            float level = depth_max;
            [unroll] for (int k = 0; k < 4; ++k)
            {
                level = lerp(level, bark_at(hit, r, i.foot, i.size.y, species, seed, fp, true).h, 0.7);
                hit = uv - vt * (depth_max - level);
            }
        }
        b = bark_at(hit, r, i.foot, i.size.y, species, seed, fp, false);
        float e = max(fp, 0.0007);
        float hx = bark_at(hit + float2(e / girth, 0.0), r, i.foot, i.size.y, species, seed, fp, false).h;
        float hy = bark_at(hit + float2(0.0, e), r, i.foot, i.size.y, species, seed, fp, false).h;
        float2 slope = float2(hx - b.h, hy - b.h) / e * detail;
        slope /= 1.0 + 0.35 * length(slope);
        n = normalize(ng - round * slope.x - along * slope.y);
        // Cracks see less sky, and the sun only when it stands over them.
        ao = 1.0 - 0.60 * b.crack * detail;
        float2 lt = float2(dot(l, round) / girth, dot(l, along)) / max(dot(l, ng), 0.2);
        float reach = 0.3 * depth_max;
        float over = bark_at(hit + lt * reach, r, i.foot, i.size.y, species, seed, fp, true).h - b.h - reach;
        shade = 1.0 - detail * smoothstep(0.0, 0.2 * depth_max, over);
    }
    else
    {
        b.h = 0.0; b.crack = BARK_FAR.y; b.tone = BARK_FAR.z; b.red = BARK_FAR.w;
    }
    // Colour: weathered skin, inner bark where it has flaked, dark crack floors.
    float old = smoothstep(0.03, 0.10, r);
    int wn = max(int(6.2831853 * i.foot * 6.0), 2);
    float patch = vnoise(float2(i.uv.x * wn, i.uv.y * 2.3), wn, seed + 31u);
    b.crack = lerp(BARK_FAR.y, b.crack, detail);
    b.tone = lerp(BARK_FAR.z, b.tone, detail);
    b.red = lerp(BARK_FAR.w, b.red, detail);
    float3 rho = BARK_SKIN[species] * lerp(0.72, 1.0, old) * b.tone * (1.0 + 0.16 * patch) * (0.86 + 0.28 * h01(i.seed + 3u));
    rho = lerp(rho, BARK_RED[species], b.red);
    rho = lerp(rho, BARK_DEEP[species], 0.85 * b.crack);
    if (species != 4u)
    {
        // Crusts of pale lichen, moss at the foot on the side away from the sun.
        int ln = max(int(6.2831853 * i.foot * 30.0), 3);
        float crust = vnoise(float2(i.uv.x * ln, i.uv.y * 30.0), ln, seed + 41u) + 0.7 * patch;
        float pale = smoothstep(0.75, 0.95, crust) * (1.0 - b.crack) * detail;
        rho = lerp(rho, float3(0.27, 0.29, 0.23), 0.55 * pale);
        float moss = smoothstep(0.15, 0.6, 0.55 * i.n.y + 0.5 * patch + 0.35 - 1.1 * i.size.y) * step(0.06, r);
        rho = lerp(rho, float3(0.045, 0.054, 0.022) * (0.3 + 0.6 * b.tone), 0.45 * moss);
        // Resin runs from old wounds.
        float2 cell = float2(floor(i.uv.x * 3.0), floor(i.uv.y / 1.7));
        uint hr = hash(uint(cell.x) * 7919u ^ uint(int(cell.y)) * 104729u ^ seed);
        float2 q = float2((frac(i.uv.x * 3.0) - 0.2 - 0.6 * h01(hr)) * girth / 3.0, (frac(i.uv.y / 1.7)) * 1.7 - 0.5);
        float run = 0.05 + 0.4 * h01(hr + 1u);
        float wide = (0.004 + 0.006 * h01(hr + 2u)) * (0.6 + 0.6 * h01(hr ^ uint(int(floor(q.y * 60.0)))));
        float resin = h01(hr + 3u) < 0.35 ? smoothstep(wide, wide * 0.5, abs(q.x)) * step(0.0, q.y) * step(q.y, run) : 0.0;
        rho = lerp(rho, float3(0.42, 0.36, 0.24), 0.7 * resin * detail * step(0.06, r));
    }
    // Soil splash and needles caught at the foot, below the ground line of the uphill side.
    float soil = 0.7 * (1.0 - smoothstep(-0.45, 0.06, i.size.y + 0.16 * patch + 0.1 * (b.tone - 1.0)));
    rho = lerp(rho, float3(0.060, 0.045, 0.032), soil);

    float nl = dot(n, l);
    float facing = saturate(nl) * smoothstep(-0.05, 0.12, dot(ng, l));
    float top = a.crown.y + (a.crown.x - a.crown.y);
    float along_crown = saturate(i.size.y / max(top, 1.0));
    // The crown above and the stand around: sky from the sides at the foot, little inside.
    float open = lerp(0.46, 0.26, smoothstep(0.08, 0.45, along_crown)) + 0.5 * smoothstep(0.75, 1.0, along_crown);
    open *= 1.0 - 0.35 * soil;
    float3 h = normalize(l + v);
    float spec = 0.02 * pow(saturate(dot(n, h)), 12.0);
    float3 direct = fr.sun_w.rgb * facing * shade * (rho + spec);
    float3 sky = fr.sky_w.rgb * rho * open * ao * (0.62 + 0.38 * n.z);
    sky += ground_bounce(n) * rho * 0.55 * ao;
    // Light scattered among the crowns arrives from the sun's side and is green.
    sky += fr.sun_w.rgb * saturate(fr.sun.z + 0.15) * rho * float3(0.030, 0.036, 0.022) * ao * (0.6 + 0.4 * dot(ng, l));
    if (fr.plant_snow.x > 0.0)
    {
        float cap = saturate(fr.plant_snow.x * smoothstep(0.25, 0.75, ng.z + 0.15 * patch));
        direct = lerp(direct, fr.sun_w.rgb * float3(.83, .89, .95) * saturate(dot(ng, l)), cap);
        sky = lerp(sky, fr.sky_w.rgb * float3(.83, .89, .95) * open * 1.4, cap);
    }
    float3 sum = direct + sky;
    float3 y = float3(0.25, 0.6, 0.15);
    FsOut o;
    o.surface = float4(sum, 1.0 + saturate(dot(direct, y) / max(dot(sum, y), 1e-8)));
    o.motion = i.motion;
    return o;
}
