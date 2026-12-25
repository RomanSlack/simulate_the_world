// trees_conifer.shoots (../src/shoots.rs, proposed ADR 0106): near conifers' twigs, needles,
// cones and lichen, pulled from 16 byte shoots and made in the vertex stage. Every element is
// one opaque quad turned to the eye about its own axis. Writes vis.depth and
// trees_broadleaf.surface (rgb shade in terrain's units, a = 1 + direct share), as
// broadleaf.slang does. No `continue` or `break` in loops (they hung the L40S).

#include "../../../weather/shaders/crown.slang"

struct Frame
{
    float4x4 view_proj;
    float4 enu_e; // w: wind east (m/s)
    float4 enu_n; // w: wind north
    float4 enu_u;
    float4 sun;   // xyz: direction (ENU); w: radians per pixel
    float4 sun_w;
    float4 sky_w; // w: snow-covered ground fraction
    float4 plant_snow;
    float4 crown_gust[2];
    float4 misc;  // x: 1 in the sun map; y: 1 the sun map exists; z: debug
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

[shader("vertex")]
VOut shoots_vs(uint vid : SV_VulkanVertexID,
               [[vk::location(0)]] float4 ipos, [[vk::location(1)]] float2 irot,
               [[vk::location(2)]] uint iseed, [[vk::location(3)]] uint iarch,
               [[vk::location(4)]] uint4 chunk, [[vk::location(5)]] float4 lod)
{
    VOut o;
    Arch a = archs[iarch];
    uint species = uint(a.crown.w);
    Spec s = specs[species];
    uint quad = vid >> 2u;
    uint corner = vid & 3u;
    uint index = quad / chunk.z;
    uint sub = quad % chunk.z;
    bool gone = index >= chunk.y;
    uint4 rec = shoots[chunk.x + min(index, chunk.y - 1u)];
    float scale = ipos.w;
    bool caster = fr.misc.x > 0.5;

    float rank = float(chunk.w + index);
    gone = gone || rank >= lod.y;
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
    float dist = length(ipos.xyz + base);
    float px = dist * fr.sun.w;

    // The element's own axis, start, length, width.
    float3 e0 = base, ed = axis, n = up;
    float el = slen, ew = 2.0 * radius * sqrt(scale), taper = 1.0, truew = ew;
    uint element = WOOD;
    float inside = 1.0; // sun and sky reaching this element past its own shoot
    float2 inner = 1.0; // at its base, at its tip
    if (chunk.z == 1u)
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
    float3 local = e0 + ed * (t * el) + side * (0.5 * w * x * (t > 0.5 ? taper : 1.0));
    // Needles bend a little toward the light.
    float3 pw = local + ipos.xyz;

    // Wind: the stem bend of broadleaf.slang, so wood and needles stay together; young shoots
    // also tremble.
    float2 air = float2(fr.enu_e.w, fr.enu_n.w);
    float height = max(0.0, lp.z * scale);
    float flex = .0012 + .0008 * (float(iseed & 255u) / 255.);
    float3 root = ipos.x * fr.enu_e.xyz + ipos.y * fr.enu_n.xyz + ipos.z * fr.enu_u.xyz;
    pw.xy += crown_pressure(root, fr.crown_gust) * air * (flex * height * height / ((3. + height) * (1. + .035 * length(air))));
    float3 e = pw.x * fr.enu_e.xyz + pw.y * fr.enu_n.xyz + pw.z * fr.enu_u.xyz;
    o.pos = gone ? float4(2.0, 2.0, 0.5, 1.0) : mul(fr.view_proj, float4(e, 1.0));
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

float3 ground_bounce(float3 n)
{
    // Needle litter and shade plants under a stand.
    float3 rho = lerp(float3(.075, .060, .035), float3(.81, .84, .86), fr.sky_w.w);
    return rho * (fr.sun_w.rgb * max(fr.sun.z, 0.0) + fr.sky_w.rgb) * (0.5 - 0.5 * n.z);
}

float schlick(float c) { float m = saturate(1.0 - c); float m2 = m * m; return 0.04 + 0.96 * m2 * m2 * m; }

[shader("fragment")]
float4 shoots_fs(VOut i) : SV_Target0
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
                rho = lerp(rho, float3(0.17, 0.21, 0.19), near * (1.0 - smoothstep(0.14, 0.24, abs(abs(x) - 0.48))));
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
    float spec = gloss * 0.25 * a2 * schlick(dot(h, v)) / (den * den * lerp(saturate(dot(n, v)), 1.0, 0.5 * rough) * lerp(saturate(nl), 1.0, 0.5 * rough) + 1e-3);
    float3 direct = fr.sun_w.rgb * i.light.x * own * (rho * nls + tau * saturate(-nl + 0.2 * wrap) + min(spec, 1.2) * saturate(nl));
    float open = i.light.y * (0.45 + 0.55 * own);
    float3 around = rho * (0.62 + 0.38 * n.z) + tau * (0.62 - 0.38 * n.z);
    float sheen = gloss * 0.045 * (1.0 + 2.0 * pow(1.0 - saturate(dot(n, v)), 3.0));
    float3 sky = fr.sky_w.rgb * open * (around + sheen * (0.6 + 0.4 * n.z));
    sky += ground_bounce(n) * rho * (0.2 + 0.8 * i.light.y);
    // Light that already met needles: greener, reaches further in.
    float3 w = s.refl.rgb + s.trans.rgb;
    direct += fr.sun_w.rgb * saturate(fr.sun.z + 0.25) * i.light.z * w * rho * 0.45 * (0.4 + 0.6 * own);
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
    return float4(sum, 1.0 + saturate(dot(direct, y) / max(dot(sum, y), 1e-8)));
}
