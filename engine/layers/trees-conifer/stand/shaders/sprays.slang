// trees_conifer.sprays (../src/grown.rs, proposed ADR 0174): a conifer shoot as a volume of
// needles. One quad covers the shoot's cylinder of needles as the eye sees it. The fragment stage
// finds which needles cross the ray: three families between the front and the rim on either side,
// each needle leaving the twig at the species' angle, so the pattern turns with the view and has
// no plane of its own. Needles merge as pixels grow, and past about 10 m only the needle density
// along the ray decides (1 - exp(-density * chord)). Light is shoots_fs's, as for the single
// needles of ADR 0106 that take over within a few metres. No `continue` or `break` in loops.

#include "shoots.slang"

struct SOut
{
    float4 pos : SV_Position;
    float3 wp : WP;                      // camera-relative ENU
    float2 at : AT;                      // across (-1, 1); along the drawn axis from its start (m)
    float4 light : LIGHT;
    nointerpolation float3 axis : AXIS;
    nointerpolation float3 up : UP;
    nointerpolation float4 shape : SHAPE; // half width (m), drawn length (m), sine to the eye, twig radius (m)
    nointerpolation float3 tint : TINT;
    nointerpolation uint kind : KIND;    // element | species << 4 | shoot kind << 8
    nointerpolation uint id : ID;
    float2 motion : MOTION;
};

[shader("vertex")]
SOut sprays_vs(uint vid : SV_VulkanVertexID,
               [[vk::location(0)]] float4 ipos, [[vk::location(1)]] float2 irot,
               [[vk::location(2)]] uint iseed, [[vk::location(3)]] uint iarch,
               [[vk::location(4)]] uint4 chunk, [[vk::location(5)]] float4 lod)
{
    SOut o;
    Arch a = archs[iarch];
    uint species = uint(a.crown.w);
    Spec s = specs[species];
    uint index = vid >> 2u;
    uint corner = vid & 3u;
    uint4 rec = shoots[chunk.x + min(index, chunk.y - 1u)];
    float scale = ipos.w;
    bool caster = fr.misc.x > 0.5;
    float rank = float(chunk.w + index);
    float2 thinned = shoot_lod(rank, lod.y, lod.z);
    float grow = thinned.x, area = thinned.y;
    bool gone = index >= chunk.y || rank >= lod.y;

    float3 lp = a.corner.xyz + a.corner.w * float3(float(rec.x & 65535u), float(rec.x >> 16u), float(rec.y & 65535u)) / 65535.0;
    float3 axis = unoct((rec.y >> 16u) & 255u, rec.y >> 24u);
    float3 u0 = normalize(cross(abs(axis.z) < 0.9 ? float3(0, 0, 1) : float3(1, 0, 0), axis));
    float roll = float(rec.z & 255u) * (6.2831853 / 256.0);
    float3 up = u0 * cos(roll) + cross(axis, u0) * sin(roll);
    float slen = float((rec.z >> 8u) & 255u) * 0.0012 * scale;
    uint kind = (rec.z >> 16u) & 15u;
    float radius = 0.0006 * pow(1.3, float((rec.z >> 20u) & 15u)) * sqrt(scale);
    uint id = hash(rec.z ^ rec.x * 2654435761u ^ iseed);
    bool leafy = kind <= 1u;
    axis = yaw(axis, irot);
    up = yaw(up, irot);
    float3 base = yaw(lp * scale, irot) + ipos.xyz;
    float3 eye = caster ? fr.sun.xyz : -normalize(base + axis * 0.5 * slen);
    float px = length(base) * fr.sun.w;

    // The cylinder of needles, seen from the eye.
    float c = dot(axis, eye);
    float sn = sqrt(max(1.0 - c * c, 1e-4));
    float3 along = (axis - eye * c) / sn;
    float3 side = cross(along, eye);
    float nl = s.refl.w;
    float half_w = radius, before = 0.0, after = 0.0;
    uint element = WOOD;
    if (leafy)
    {
        element = NEEDLE;
        half_w = radius + nl * sin(s.bark.w);
        before = half_w * abs(c);
        after = nl * (0.95 * cos(s.bark.w) * sn + sin(s.bark.w) * abs(c));
        // Fewer shoots stand for all of them: each covers more, first in width.
        float2 size = spray_size(slen + nl, 2.0 * half_w, area, grow);
        float k = size.x / (slen + nl);
        float mid = 0.5 * slen;
        base += axis * (mid - 0.5 * slen * k);
        slen *= k;
        before *= k;
        after *= k;
        half_w = 0.5 * size.y;
        if (caster)
            half_w = max(half_w * 0.85, 0.0);
    }
    else if (kind == 4u)
        half_w = 0.014;
    else
    {
        // Thin wood: a line of most of a pixel, and fewer lines, not a haze.
        float line = caster ? 0.0 : 0.35 * px;
        gone = gone || h01(id + 21u) * line > radius * min(area, 3.0);
        half_w = max(radius, line) * grow;
    }
    float t = corner >= 2u ? 1.0 : 0.0;
    float x = (corner == 1u || corner == 2u) ? 1.0 : -1.0;
    float3 pw = base + axis * (t * slen) + along * (t > 0.5 ? after : -before) + side * (x * half_w);
    float3 was = sway_point(pw, ipos.xyz, a.crown.x * scale, iseed);
    float3 e = ecef(pw);
    o.motion = object_motion(fr.view_proj, e, ecef(was));
    o.pos = gone ? float4(2.0, 2.0, 0.5, 1.0) : mul(fr.view_proj, float4(e, 1.0));
    o.wp = pw;
    o.at = float2(x, t > 0.5 ? slen * sn + after : -before);
    o.axis = axis;
    o.up = up;
    o.shape = float4(half_w, slen * sn, sn, radius);
    o.kind = element | species << 4u | kind << 8u;
    o.id = id;

    // Optical depth of the crown toward the sun and the sky (as shoots_vs).
    float3 dp = float3(float(rec.w & 31u), float((rec.w >> 10u) & 31u), float((rec.w >> 20u) & 31u)) / 8.0 * scale;
    float3 dn = float3(float((rec.w >> 5u) & 31u), float((rec.w >> 15u) & 31u), float((rec.w >> 25u) & 31u)) / 8.0 * scale;
    float3 l = yaw(fr.sun.xyz, float2(irot.x, -irot.y));
    float depth = dot(float3(l.x >= 0.0 ? dp.x : dn.x, l.y >= 0.0 ? dp.y : dn.y, l.z >= 0.0 ? dp.z : dn.z), l * l);
    float away = length(cross(e, ecef(fr.sun.xyz)));
    float mapped = fr.misc.y * (1.0 - smoothstep(205.0, 250.0, away));
    float clear = exp(-depth * lerp(1.0, 0.30, mapped));
    float fleck = 0.6 * cell_hash(lp * scale * 6.0, iseed) + 0.4 * h01(id + 3u);
    float crisp = saturate(1.5 - px * 60.0);
    float lit = smoothstep(-0.18, 0.18, clear - (0.08 + 0.84 * fleck));
    float sun = lerp(clear, lit, 0.35 + 0.55 * crisp);
    float sky = 0.42 * exp(-0.8 * dp.z)
              + 0.125 * (exp(-0.8 * dp.x) + exp(-0.8 * dn.x) + exp(-0.8 * dp.y) + exp(-0.8 * dn.y))
              + 0.08 * exp(-0.8 * dn.z);
    o.light = float4(sun, sky, exp(-0.4 * depth) * (1.0 - 0.7 * sun), 1.0);

    float ht = h01(iseed ^ 0x51f3u) - 0.5, vt = h01(iseed ^ 0x9a21u);
    float hb = cell_hash(lp * 0.7, iseed + 5u) - 0.5;
    float hl = h01(id + 7u) - 0.5;
    float warm = ht * 0.34 + hb * 0.22 + hl * 0.22 + (kind == 1u ? 0.18 : 0.0);
    float3 tint = float3(1.0 + warm, 1.0 + 0.45 * warm, 1.0 - 0.45 * warm) * (0.84 + 0.32 * vt) * (1.0 + 0.3 * hl + 0.25 * hb);
    o.tint = leafy ? tint : float3(0.8 + 0.4 * h01(id + 13u));
    return o;
}

// A shoot or needle that points at the eye has no direction on the screen: short, never NaN.
float3 unit(float3 a) { return a / max(length(a), 1e-3); }

[shader("fragment")]
FsOut sprays_fs(SOut i)
{
    uint kind = i.kind >> 8u;
    uint element = i.kind & 15u;
    Spec s = specs[(i.kind >> 4u) & 15u];
    float3 v = -normalize(i.wp);
    float px = length(i.wp) * fr.sun.w;
    float x = i.at.x, y = i.at.y;
    float half_w = i.shape.x, drawn = i.shape.y, sn = i.shape.z;
    float c = dot(i.axis, v);
    float3 along = unit(i.axis - v * c);
    float3 side = cross(along, v);
    float3 front = unit(v - i.axis * c);

    VOut q;
    q.pos = i.pos;
    q.wp = i.wp;
    q.motion = i.motion;
    q.light = i.light;
    q.tint = i.tint;
    q.side = side;
    q.n = v;
    q.uv = float2(x, 0.5);
    q.kind = i.kind;
    q.wide = float2(1.0, 2.0 * half_w / px);
    if (element == NEEDLE)
    {
        float nl = s.refl.w, nw = s.under.w;
        float so = sin(s.bark.w), co = cos(s.bark.w);
        float swell = half_w / (i.shape.w + nl * so); // over the shoot's own width, when it stands for others
        float len = nl * swell;
        float r = abs(x) * half_w;
        // A twelfth of the needles in each family (three depths, two sides, front and back).
        float gap = 12.0 / s.trans.w * max(sn, 0.25);
        float duty = saturate(nw / (gap * 0.75));
        // Needles merge in powers of two so that one is about 1.4 pixels wide.
        float want = max(1.4 * px / nw, 1.0);
        float merge = exp2(ceil(log2(want) - h01(i.id + 41u)));
        float streaks = 1.0 - smoothstep(4.0, 9.0, want / fr.misc.w);
        float3 radial = 0.0;
        float reach = 0.0, across = 0.0;
        uint needle = 0u;
        bool hit = false;
        if (h01(i.id + 43u) < streaks)
        {
            float pick = gap * merge;
            [unroll] for (int k = 0; k < 6; ++k)
            {
                // Front to back: 0 to 2 face the eye, 3 to 5 lie behind the twig.
                int f = k < 3 ? k : 5 - k;
                float sf = f == 0 ? 0.32 : (f == 1 ? 0.74 : 0.98);
                float cf = (k < 3 ? 1.0 : -1.0) * sqrt(1.0 - sf * sf);
                uint fam = i.id + uint(k) * 97u + (x > 0.0 ? 13u : 0u);
                float qn = r / (len * so * sf + 1e-5);
                float step_y = len * (co * sn - so * cf * c);
                // The needle curves toward the shoot's end.
                float t = y - step_y * qn * (0.85 + 0.15 * qn);
                float row = t / pick + h01(fam);
                float n0 = floor(row);
                uint hn = hash(fam * 31u + uint(int(n0) + 4096));
                float jit = (h01(hn) - 0.5) * 0.5;
                float w = abs(frac(row) - 0.5 - jit * (1.0 - duty)) * 2.0;
                float tall = 0.74 + 0.36 * h01(hn + 1u);
                bool on = w < duty * lerp(1.15, 0.55, qn) && qn < tall && t > 0.0 && t < drawn;
                // The end of a twig closes with needles round the bud.
                if (on && !hit)
                {
                    hit = true;
                    radial = side * (x > 0.0 ? sf : -sf) + front * cf;
                    reach = qn;
                    across = (frac(row) - 0.5 - jit * (1.0 - duty)) * 2.0 / duty;
                    needle = hn;
                }
            }
            if (!hit && kind == 1u && y > drawn - 0.3 * len)
            {
                float2 d = float2(x * half_w, y - drawn + 0.3 * len);
                float far = length(d) / (len * 1.15);
                float ang = atan2(d.x, max(d.y, 1e-5)) * 5.0 / merge + h01(i.id + 77u);
                uint hn = hash(i.id * 31u + uint(int(floor(ang)) + 64));
                if (far < 0.75 + 0.25 * h01(hn) && abs(frac(ang) - 0.5) * 2.0 < 0.75 - 0.4 * far)
                {
                    hit = true;
                    radial = normalize(side * d.x / (len * 1.2) + front * 0.6);
                    reach = far;
                    needle = hn;
                }
            }
            q.wide = float2(merge, nw * merge / px);
        }
        else
        {
            // Needle density along the ray. Tufts of needles, slanted like the needles and about
            // two pixels thick, end at different lengths, so the rim stays ragged at any distance.
            float tuft = exp2(ceil(log2(max(1.6 * px, 0.0035)))); // steps with the distance, so rows do not slide
            float slant = y - r * (co * sn / so) * 0.8;
            uint row = uint(int(floor(slant / tuft + h01(i.id + 51u))) + 512) * 2u + (x > 0.0 ? 1u : 0u);
            float rim = fr.enu_n.w * lerp(fr.enu_u.w, 1.0, h01(i.id * 31u + row * 7919u));
            // A shoot ends in a point.
            rim *= lerp(0.30, 1.0, saturate((drawn + 0.35 * len - slant) / (1.6 * len)));
            float ends = saturate((slant + 0.4 * len) / (0.4 * len)) * saturate((drawn + 0.25 * len - slant) / (0.3 * len));
            float chord = sqrt(saturate(1.0 - x * x));
            float cover = (1.0 - exp(-fr.enu_e.w * chord)) * ends;
            float cell = exp2(ceil(log2(px * 1.2)));
            uint hn = hash(i.id * 31u + uint(int(floor(x * half_w / cell)) + 512) * 7919u + uint(int(floor(y / cell)) + 512) * 104729u);
            hit = h01(hn) < cover && abs(x) < rim;
            radial = side * x + front * chord;
            reach = 0.45 + 0.45 * abs(x);
            needle = hn;
            q.wide = float2(8.0, 1.0);
        }
        if (hit)
        {
            float comb = s.twig.w;
            float3 ed = normalize(i.axis * co + radial * so);
            float3 n = i.up * (0.55 + 0.45 * comb) + radial * 0.6;
            n -= ed * dot(n, ed);
            q.n = normalize(n);
            q.side = unit(cross(ed, v) + side * 1e-3);
            q.uv = float2(across, reach);
            float to_sun = dot(radial, fr.sun.xyz);
            q.light.w = lerp(exp(-0.95 * (1.0 - 0.75 * to_sun)), exp(-0.55 * saturate(0.35 - to_sun)), saturate(reach));
            q.tint *= 0.82 + 0.36 * h01(needle + 5u);
        }
        else
        {
            // The twig itself, seen between the needles.
            if (r > max(i.shape.w, 0.3 * px) || y > drawn || y < 0.0 || swell > 1.5)
                discard;
            q.kind = WOOD | (i.kind & 0xfffffff0u);
            q.tint = 0.7;
            q.light.w = 0.35;
            q.uv = float2(r / max(i.shape.w, 0.3 * px) * sign(x), 0.5);
        }
    }
    else if (kind == 4u)
    {
        // Cone: scales in rows on a spindle.
        float t = saturate(y / max(drawn, 1e-4));
        float wide = pow(saturate(4.0 * t * (1.0 - 0.85 * t)), 0.55);
        if (abs(x) > wide)
            discard;
        float2 g = float2(x / max(wide, 0.05) * 2.2, y / 0.008);
        g.x += 0.5 * (floor(g.y) - 2.0 * floor(0.5 * floor(g.y)));
        q.kind = SCALE | (i.kind & 0xfffffff0u);
        q.n = normalize(side * x + front * sqrt(saturate(1.0 - x * x)) + i.axis * 0.3);
        q.uv = float2(frac(g.x) * 2.0 - 1.0, frac(g.y));
    }
    return shoots_fs(q);
}
