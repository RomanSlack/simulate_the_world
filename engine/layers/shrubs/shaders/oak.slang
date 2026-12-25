// shrubs.oak (src/oak.rs, ADR 0180): oak and maple brush within about 400 m as grown clumps
// (src/oak_grow.rs). One compute pass culls the placed clumps and picks a level for each; one
// draw per level pulls the clump's records from the vertex index:
//   leaves    a lobed, bent card per leaf, thinned with distance, the rest grown to keep the area
//   rosettes  a card per shoot tip with its eight leaves cut out of it
//   tufts     a low dome per tuft: together the closed, lumpy shell
// Light inside the clump is baked per record (optical depth by direction, share of the sky).
// Output: trees_broadleaf.surface units, rgb shade, a = 1 + direct share.

#include "../../procgen-core/shaders/procgen.slang"
#include "../../plant-motion/shaders/sway.slang"
#include "../../materials/shaders/include/foliage.slang"

struct Frame
{
    float4x4 view_proj; // camera-relative ECEF -> clip
    float4x4 sun_proj;  // camera-relative ECEF -> the trees' sun depth map; [3][3] 0: none
    float4 sun;         // direction (ECEF); w radians per pixel
    float4 sun_w;       // w 1: drawing the sun depth map
    float4 sky_w;       // w number of clumps
    float4 origin;      // placement centre from the camera (m); w detail bias
    float4 fade;        // clumps fade out between y and x (m); z, w level gains for calibration
    float4 planes[4];
    float4 wind_field[WIND_ROWS];
};
struct Clump
{
    float4 pos_h;  // base from the placement centre, height
    float4 up_r;   // ground vertical, crown radius
    float4 tint;   // colour factor; w closure of the canopy around it
    uint seed;
    uint form;
    float u;       // handover hash
    uint slope;    // ground rise east and north over SLOPE_MAX, two snorm16
};
struct Elem
{
    float4 a;
    uint4 b;
};
[[vk::binding(0, 0)]] ConstantBuffer<Frame> F;
[[vk::binding(1, 0)]] StructuredBuffer<Clump> clumps;
[[vk::binding(2, 0)]] StructuredBuffer<Elem> elems;
[[vk::binding(3, 0)]] RWStructuredBuffer<uint2> visible;
[[vk::binding(4, 0)]] RWStructuredBuffer<uint> args;

static const uint WOOD = 96u;      // src/oak_grow.rs
static const uint LEAVES = 4096u;
static const uint ROSETTES = 512u;
static const uint TUFTS = 64u;
static const uint STRIDE = WOOD + LEAVES + ROSETTES + TUFTS;
static const float TAU_MAX = 8.0;
static const float SLOPE_MAX = 4.0;     // src/oak.rs
static const uint MAX_CLUMPS = 262144u; // src/oak.rs
static const uint LEVELS = 7u;         // src/oak.rs LEVELS, then the sun map's draw
// nominal height and radius of the forms (src/oak_grow.rs SPECS)
static const float2 FORM[8] = { float2(4.6, 1.75), float2(4.6, 1.70), float2(4.4, 1.80), float2(2.8, 1.50), float2(2.8, 1.45), float2(1.3, 1.05), float2(2.8, 1.60), float2(2.3, 1.55) };
static const float TAU = 6.2831853;

float3 rnd3(uint a, uint b) { return float3(pcg3d(uint3(a, b, a ^ 0x5bd1e995u)) >> 8u) / 16777216.0; }
float3 snorm10(uint v)
{
    return float3(int3(int(v << 22u) >> 22, int(v << 12u) >> 22, int(v << 2u) >> 22)) / 511.0;
}
float4 snorm8(uint v)
{
    return float4(int4(int(v << 24u) >> 24, int(v << 16u) >> 24, int(v << 8u) >> 24, int(v) >> 24)) / 127.0;
}
float4 unorm8(uint v) { return float4(uint4(v, v >> 8u, v >> 16u, v >> 24u) & 255u) / 255.0; }

// Weight of the trees' sun depth map at p, as the resolve fades it (app.slang direct_visibility).
float map_weight(float3 p)
{
    if (F.sun_proj[3][3] == 0.0)
        return 0.0;
    float2 q = mul(F.sun_proj, float4(p, 1.0)).xy;
    return 1.0 - smoothstep(0.84, 0.998, max(abs(q.x), abs(q.y)));
}

void emit(uint level, uint i, uint kind, float drawn)
{
    uint at;
    InterlockedAdd(args[level * 4u + 1u], 1u, at);
    visible[level * MAX_CLUMPS + at] = uint2(i | (kind << 24u), asuint(drawn));
}

[shader("compute")]
[numthreads(64, 1, 1)]
void cull_cs(uint3 id : SV_DispatchThreadID)
{
    uint i = id.x;
    if (i >= uint(F.sky_w.w))
        return;
    Clump c = clumps[i];
    float3 base = F.origin.xyz + c.pos_h.xyz;
    float dist = length(base);
    if (c.u >= 1.0 - smoothstep(F.fade.y, F.fade.x, dist))
        return;
    float h = c.pos_h.w, r = c.up_r.w;
    float3 mid = base + c.up_r.xyz * (0.5 * h);
    float reach = max(0.7 * h, 1.7 * r);
    if (map_weight(mid) > 0.0)
        emit(LEVELS, i, 3u, 10.0);
    bool inside = true;
    [unroll] for (uint k = 0u; k < 4u; k++)
        inside = inside && dot(F.planes[k].xyz, mid) + F.planes[k].w > -reach;
    if (!inside)
        return;
    float size = r / FORM[c.form].y;                            // leaves grow with the crown: same leaf area index
    // pixels per nominal metre; each clump changes level at its own distance
    float px = size * F.origin.w * (0.86 + 0.28 * frac(c.u * 13.7)) / (max(length(mid) - r, 0.3) * F.sun.w);
    float leaf = 0.105 * px / 3.2;    // a leaf's length over the least one drawn (3.2 px)
    float shoot = 0.24 * px / 3.6;
    if (leaf > 0.48)
    {
        float k = float(LEAVES) * min(leaf * leaf, 1.0);
        emit(k > 2048.0 ? 0u : k > 1024.0 ? 1u : 2u, i, 0u, k);
    }
    else if (shoot > 0.62)
    {
        float k = float(ROSETTES) * min(shoot * shoot, 1.0);
        emit(k > 256.0 ? 3u : 4u, i, 1u, k);
    }
    else
    {
        float t = 0.55 * px / 3.6;
        float k = clamp(float(TUFTS) * t * t, 20.0, float(TUFTS));
        emit(k > 32.0 ? 5u : 6u, i, 2u, k);
    }
}

struct VOut
{
    float4 pos : SV_Position;
    float3 n : NRM;
    float3 wp : WP;
    float2 uv : UV;                        // leaf: across (-1 to 1), along (0 to 1); shoot, tuft: in its plane; wood: across, metres up
    nointerpolation float4 refl : REFL;    // without gloss; w optical depth toward the sun
    nointerpolation float4 trans : TRANS;  // w hash
    nointerpolation float4 light : LIGHT;  // sun reaching it, sky access, kind (0 leaf, 1 rosette, 2 tuft, 3 wood), size (px)
    float2 motion : MOTION;
};

// As near.slang: length factor of one record (x) and area factor of all (y) at k of full.
float2 lod_of(float rank, float k, float full)
{
    float band = min(0.2 * k, full - k);
    return float2(saturate((k - rank) / max(band, 1e-3)), full / (k - band * 2.0 / 3.0));
}

[shader("vertex")]
VOut oak_vs(uint vid : SV_VulkanVertexID, [[vk::location(0)]] uint2 vis)
{
    VOut o;
    Clump c = clumps[vis.x & 0xffffffu];
    uint kind = vis.x >> 24u; // 3: tufts into the sun map
    bool caster = kind == 3u;
    kind = min(kind, 2u);
    float drawn = asfloat(vis.y);
    float3 root = F.origin.xyz + c.pos_h.xyz;
    float3 up = c.up_r.xyz;
    float3 east = normalize(cross(float3(0.0, 0.0, 1.0), up)), north = cross(up, east);
    float yaw = TAU * float(c.seed & 0xffffu) / 65536.0;
    float cy = cos(yaw), sy = sin(yaw);
    float3 ex = east * cy + north * sy, ey = north * cy - east * sy;
    float h = c.pos_h.w, r = c.up_r.w;
    float2 nominal = FORM[c.form];
    float size = r / nominal.y;
    float3 scale = float3(size, size, h / nominal.x);
    float3 sun = float3(dot(F.sun.xyz, ex), dot(F.sun.xyz, ey), dot(F.sun.xyz, up)); // clump frame
    float3 eye = -float3(dot(root, ex), dot(root, ey), dot(root, up));
    float closed = c.tint.w;
    uint first = c.form * STRIDE;
    uint wood = kind == 0u ? WOOD : (kind == 1u ? 24u : 0u);
    uint verts = kind == 2u ? 18u : 6u;
    uint e = vid / verts, v = vid % verts;
    float3 p, n;
    bool gone = false;
    float px = 1.0 / (max(length(root), 0.3) * F.sun.w);
    if (e < wood)
    {
        // a strip that faces the camera
        Elem s = elems[first + e];
        uint corner = v < 3u ? v : (v == 3u ? 0u : v - 2u);
        float3 a = s.a.xyz * scale, b = asfloat(s.b.xyz) * scale;
        bool end = corner >= 2u;
        float sd = (corner == 1u || corner == 2u) ? 1.0 : -1.0;
        float3 at = end ? b : a;
        float3 ax = normalize(b - a + float3(0.0, 0.0, 1e-5));
        float3 across = normalize(cross(ax, normalize(eye - at)) + 1e-5);
        float rad = (end ? asfloat(s.b.w) : s.a.w) * lerp(1.0, scale.x, 0.7);
        rad = max(rad, 0.35 / px); // a thin stem keeps a pixel's width: fewer and darker would shimmer
        p = at + across * (sd * rad);
        n = normalize(cross(across, ax));
        n = dot(n, eye - at) < 0.0 ? -n : n;
        n = normalize(n + across * (sd * 0.8));
        gone = s.a.w <= 0.0;
        float zr = saturate(at.z / h);
        // grey bark, paler on young wood; under the leaves little sun and sky
        float3 hs = rnd3(c.seed, e / 5u);
        o.refl = float4(float3(0.165, 0.150, 0.130) * (0.75 + 0.5 * hs.x), 0.0);
        o.trans = float4(0.0, 0.0, 0.0, hs.y);
        o.light = float4(lerp(0.30, 0.55, zr) * lerp(1.0, 0.45, closed), lerp(0.50, 0.42, zr) * lerp(1.0, 0.50, closed), 3.0, 2.0 * rad * px);
        o.uv = float2(sd, at.z);
    }
    else
    {
        uint k = e - wood;
        float full = float(kind == 0u ? LEAVES : (kind == 1u ? ROSETTES : TUFTS));
        Elem s = elems[first + WOOD + (kind == 0u ? 0u : (kind == 1u ? LEAVES : LEAVES + ROSETTES)) + min(k, uint(full) - 1u)];
        float2 lod = lod_of(float(k), drawn, full);
        gone = float(k) >= drawn;
        float4 look = unorm8(s.b.w);
        float len = s.a.w * size * sqrt(caster ? 2.0 : lod.y) * lod.x * (kind == 1u ? 1.15 : 1.0);
        float3 at = s.a.xyz * scale;
        float3 nn = snorm10(s.b.x), along = snorm10(s.b.y);
        if (kind == 0u)
        {
            uint corner = v < 3u ? v : (v == 3u ? 0u : v - 2u);
            float2 cn = float2((corner == 1u || corner == 2u) ? 1.0 : -1.0, corner >= 2u ? 1.0 : 0.0);
            float3 across = cross(nn, along);
            // bent: the tip hangs, the halves rise from the rib
            p = at + along * (cn.y * len) + across * (cn.x * 0.325 * len) - nn * (0.16 * len * cn.y);
            n = normalize(nn - across * (cn.x * 0.35) + along * (0.25 * cn.y));
            o.uv = cn;
            gone = gone || dot(p - eye, p - eye) < 0.36;
        }
        else if (kind == 1u)
        {
            uint corner = v < 3u ? v : (v == 3u ? 0u : v - 2u);
            float2 cn = float2((corner == 1u || corner == 2u) ? 1.0 : -1.0, corner >= 2u ? 1.0 : -1.0);
            float3 e1 = normalize(cross(nn, along) + 1e-4), e2 = cross(nn, e1);
            float3 radial = e1 * cn.x + e2 * cn.y;
            p = at + radial * (0.5 * len) - nn * (0.10 * len);
            n = normalize(nn + 0.55 * radial);
            o.uv = cn;
        }
        else
        {
            // six-sided dome
            uint side = v / 3u, corner = v % 3u;
            float3 e1 = normalize(cross(nn, float3(0.31, 0.23, 0.92))), e2 = cross(nn, e1);
            uint rim = (side + (corner == 2u ? 1u : 0u)) % 6u;
            float ang = TAU * (float(rim) / 6.0) + 6.0 * look.y;
            float3 radial = e1 * cos(ang) + e2 * sin(ang);
            float jag = 0.92 + 0.26 * frac(look.z * 7.13 + float(rim) * 0.381966);
            float3 local = corner == 0u ? nn * 0.42 : radial * (1.12 * jag) - nn * 0.38;
            p = at + local * len * (caster ? 0.85 : 1.0);
            n = corner == 0u ? nn : normalize(nn * 0.35 + radial);
            o.uv = corner == 0u ? float2(0.0, 0.0) : float2(cos(ang), sin(ang));
        }
        p.z = max(p.z, 0.02);
        // light: the clump's own leaves by direction, then the canopy it stands in
        float zr = saturate(p.z / h);
        float4 lb = snorm8(s.b.z) * TAU_MAX;
        float tau = max(lb.x + dot(lb.yzw, sun), 0.0);
        tau += closed * 1.2 * max(0.72 - zr, 0.0) / max(sun.z, 0.3);
        float clear = exp(-tau);
        // the sun depth map holds what other clumps, and the far side of this one, shade
        clear = lerp(clear, 0.50 + 0.50 * sqrt(clear), map_weight(root));
        // the clump as one body: its crown stands in the light, its rim lies in the seam to the next
        float seam = smoothstep(0.35, 1.0, length(p.xy) / r) * (1.0 - 0.55 * smoothstep(0.55, 0.95, zr));
        clear *= 1.0 - 0.62 * seam * lerp(0.6, 1.0, closed);
        float one = kind == 0u ? saturate(1.7 - 0.35 * sqrt(lod.y)) : (kind == 1u ? 0.45 : 0.0); // how far the record is one leaf
        float lit = smoothstep(-0.18, 0.18, clear - (0.08 + 0.84 * look.y));
        o.light.x = lerp(clear, lit, 0.55 * one);
        o.light.y = max(look.x * lerp(1.0, lerp(0.40, 1.0, zr), closed) * (1.0 - 0.55 * seam), 0.02);
        o.light.z = float(kind);
        o.light.w = len * px;
        // leaves differ in age and tone, a card or tuft less so
        float age = (look.z - 0.5) * lerp(0.55, 1.0, one);
        float3 tone = pow(c.tint.rgb, 1.7) * float3(1.0 + 0.30 * age, 1.0 + 0.18 * age, 1.0 - 0.2 * age) * (1.0 + (look.w - 0.5) * lerp(0.14, 0.34, one));
        o.refl = float4((float3(0.076, 0.095, 0.041) - FOL_GLOSS) * tone, tau); // measured oak leaf (optics lane)
        o.trans = float4(float3(0.066, 0.092, 0.012) * tone, look.y);
        if (kind == 0u && look.w < 0.012)
            o.refl.rgb *= float3(1.9, 1.1, 0.6); // a few turned
    }
    float2 slope = float2(int2(int(c.slope << 16u) >> 16, int(c.slope) >> 16)) * (SLOPE_MAX / 32767.0);
    float3 w = ex * p.x + ey * p.y;
    float rise = dot(w, east) * slope.x + dot(w, north) * slope.y; // seated on the slope
    w += root + up * (p.z + rise * lerp(1.0, 0.6, saturate(p.z / h)));
    // the crown bends as one: the wind is read at its root; under a tenth of a pixel past 60 m
    float3 lean[2] = { float3(0.0, 0.0, 0.0), float3(0.0, 0.0, 0.0) };
    if (!caster && dot(root, root) < 3600.0)
    {
        float bend = 0.004 * p.z * p.z * (1.0 - smoothstep(40.0, 60.0, length(root)));
        [unroll] for (uint f = 0u; f < 2u; f++)
        {
            float2 air = wind_velocity(F.wind_field, root, f, 0.4);
            lean[f] = (F.wind_field[0].xyz * air.x + F.wind_field[1].xyz * air.y) * (bend / (1.0 + 0.05 * length(air)));
        }
    }
    float3 before = w + lean[1];
    w += lean[0];
    o.wp = w;
    o.n = ex * n.x + ey * n.y + up * n.z;
    if (caster)
    {
        o.pos = gone ? float4(2.0, 2.0, 0.5, 1.0) : mul(F.sun_proj, float4(w, 1.0));
        o.motion = float2(0.0, 0.0);
    }
    else
    {
        o.pos = gone ? float4(2.0, 2.0, 0.5, 1.0) : mul(F.view_proj, float4(w, 1.0));
        o.motion = object_motion(F.view_proj, w, before);
    }
    return o;
}

// Value noise in [0, 1].
float vnoise(float2 q, uint seed)
{
    float2 c = floor(q), f = q - c;
    f = f * f * (3.0 - 2.0 * f);
    uint2 u = uint2(int2(c) + 4096);
    float a = lerp(rnd3(u.x + seed, u.y).x, rnd3(u.x + 1u + seed, u.y).x, f.x);
    float b = lerp(rnd3(u.x + seed, u.y + 1u).x, rnd3(u.x + 1u + seed, u.y + 1u).x, f.x);
    return lerp(a, b, f.y);
}

struct FsOut
{
    float4 shade : SV_Target0;
    float2 motion : SV_Target1;
};

[shader("fragment")]
FsOut oak_fs(VOut i)
{
    float3 v = -normalize(i.wp);
    float3 l = F.sun.xyz;
    float3 n = normalize(i.n);
    float3 refl = i.refl.rgb, trans = i.trans.rgb;
    float open = i.light.y, sun_in = i.light.x;
    float x = dot(l, v);
    float3 direct, inner, sky;
    if (i.light.z > 2.5)
    {
        // wood: long ridges and furrows, flecks of sun through the leaves
        float2 q = float2(i.uv.x * 4.6, i.uv.y * 12.0);
        float ridge = 0.65 * vnoise(q, 7u) + 0.35 * vnoise(q * float2(2.3, 3.1) + 11.0, 7u);
        refl *= lerp(0.80, 0.50 + 0.70 * smoothstep(0.2, 0.75, ridge), saturate(1.5 - 1.2 * fwidth(q.x)));
        float2 fq = float2(i.uv.x * 0.8, i.uv.y * 8.0);
        sun_in = lerp(sun_in, smoothstep(-0.10, 0.10, sun_in - (0.12 + 0.76 * vnoise(fq + 57.0 * i.trans.w, 9u))), saturate(1.5 - 1.2 * fwidth(fq.y)));
        direct = F.sun_w.rgb * (sun_in * saturate(dot(n, l))) * refl;
        sky = F.sky_w.rgb * (open * 0.85) * refl;
        inner = F.sun_w.rgb * 0.05 * refl;
    }
    else
    {
        float3 body;
        float fine = saturate(i.light.w * 0.25 - 0.6);
        if (i.light.z < 0.5)
        {
            // Gambel oak: seven rounded lobes, sinuses halfway to the rib
            float y = i.uv.y, ax = abs(i.uv.x);
            float env = pow(saturate(sin(3.14159 * (0.06 + 0.92 * y))), 0.65) * lerp(0.72, 1.12, y);
            float lobes = lerp(0.80, 0.70 + 0.32 * cos(TAU * (3.4 * y + 0.35 * ax + 0.1)), fine);
            if (ax > env * lobes)
                discard;
            n = dot(n, v) < 0.0 ? -n : n;
            float rib = fine * (1.0 - smoothstep(0.03, 0.12, ax));
            refl *= 1.0 + 0.35 * rib;
            trans *= 1.0 - 0.5 * rib;
            body = fol_leaf(n, l, v, refl, trans, 0.35);
        }
        else if (i.light.z < 1.5)
        {
            // eight leaves around a shoot tip
            float a = atan2(i.uv.y, i.uv.x + 1e-6) / TAU + 0.5 + i.trans.w;
            float s = a * 7.0;
            float leaf = floor(s), across = abs(frac(s) - 0.5) * 2.0;
            float r = length(i.uv);
            float hl = frac(leaf * 0.618034 + i.trans.w * 17.0);
            float w = saturate(1.35 * sin(3.14159 * saturate(0.12 + 0.86 * r / (0.72 + 0.28 * hl))));
            if (r > 0.72 + 0.28 * hl || across > w)
                discard;
            float tone = 1.0 + 0.5 * (hl - 0.5);
            refl *= tone;
            trans *= tone;
            // leaves at every angle about the shoot's direction
            float side = 0.5 + 0.5 * dot(n, l);
            body = (fol_phase(refl, trans, x) + fol_phase_gloss(x)) * (0.55 + 0.9 * side * side) * F.fade.z;
        }
        else
        {
            // a tuft: leaf-sized grain, a ragged rim
            float r = length(i.uv);
            float2 q = i.uv * (i.light.w * 0.22) + 40.0 * i.trans.w; // cells about 4.5 px, no finer than they show
            float g = vnoise(q, 3u), g2 = vnoise(i.uv * 5.0 + 90.0 * i.trans.w, 5u);
            if (r > 0.62 + 0.42 * g2 && i.light.w > 2.0)
                discard;
            float tone = 1.0 + 0.55 * (g - 0.5) + 0.50 * (g2 - 0.5);
            refl *= tone;
            trans *= tone;
            float side = 0.5 + 0.5 * dot(n, l);
            body = (fol_phase(refl, trans, x) + fol_phase_gloss(x)) * (0.40 + 1.2 * side * side) * F.fade.w;
        }
        float3 w = refl + trans;
        float tau = -0.5 * log(open);
        direct = F.sun_w.rgb * sun_in * body;
        inner = F.sun_w.rgb * w * fol_fill_sun(w, tau, i.refl.w);
        sky = F.sky_w.rgb * fol_sky(refl, trans, 0.3, tau, 0.0);
    }
    // what the sun depth map or a cloud takes away: the direct part and what it feeds
    float3 sum = direct + inner + sky;
    float3 yy = float3(0.25, 0.6, 0.15);
    FsOut o;
    o.shade = float4(sum, 1.0 + saturate(dot(direct + 0.5 * inner, yy) / max(dot(sum, yy), 1e-8)));
    o.motion = i.motion;
    return o;
}
