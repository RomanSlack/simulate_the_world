// shrubs.near (src/near.rs, ADR 0095): crowns of the shrub lattice near the camera as stems and
// single leaves, from the vertex index alone. Six vertices per element: the first elements are
// stems from the root to the foliage lobes, the rest leaves on the lobes' shells, in hash order,
// so drawing the first k of them at sqrt(full / k) times the size keeps the leaf area.
// Output: trees_broadleaf.surface units, rgb shade, a = 1 + direct share.

#include "../../procgen-core/shaders/procgen.slang"
#include "autumn_leaf.slang"
#include "../../plant-motion/shaders/sway.slang"

struct Frame
{
    float4x4 view_proj; // camera-relative ECEF -> clip
    float4 sun;         // direction (ECEF); w radians per pixel
    float4 sun_w;       // w day of year + the camera's elevation (m) / 10000
    float4 sky_w;       // w 1: drawing the trees' sun depth map, 2: their fine one
    float4 winter;      // x 1 leaf-off, y snow depth on the ground (m), z snow load on plants, w thaw
    float4 wind_field[WIND_ROWS]; // layers/wind
};
[[vk::binding(0, 0)]] ConstantBuffer<Frame> F;

struct VOut
{
    float4 pos : SV_Position;
    float3 n : NRM;
    float3 wp : WP;
    float2 uv : UV;                        // x across (-1 to 1), y along (0 to 1)
    nointerpolation float3 refl : REFL;
    nointerpolation float3 trans : TRANS;
    nointerpolation float4 light : LIGHT;  // sun reaching the leaf, sky access, shape (0 lobed, 1 plain, 2 scaly bark, 4 round twig, 5 snow pad), resolved
    float2 motion : MOTION;                // NDC, this frame to the last (vis.motion)
};

static const float TAU = 6.2831853;
static const float TWIG_M = 0.0032;     // last year's shoots of Gambel oak
static const float TWIG_MIN_PX = 0.55;
static const float DEAD_LEAVES = 0.02; // oak leaves that hang on through winter (estimate)

float3 rnd3(uint a, uint b) { return float3(pcg3d(uint3(a, b, a ^ 0x5bd1e995u)) >> 8u) / 16777216.0; }

float3 sphere(float2 h)
{
    float z = 2.0 * h.x - 1.0;
    float r = sqrt(max(1.0 - z * z, 0.0));
    return float3(r * cos(TAU * h.y), r * sin(TAU * h.y), z);
}

// Foliage lobe k of a crown in the unit crown box (xy radius 1, z 0 ground to 1 top): centre
// and radius. Lobes sit in golden-angle order around the axis, higher near it.
float4 lobe(uint seed, uint k, uint n, uint kind)
{
    float3 h = rnd3(seed, 77u + k);
    float f = (float(k) + 0.5) / float(n);
    float r = sqrt(f) * 0.72;
    float a = 2.399963 * float(k) + TAU * rnd3(seed, 3u).x + 0.8 * (h.x - 0.5);
    float top = sqrt(max(1.0 - r * r * 0.95, 0.05));
    float R = kind == 0u ? 0.34 + 0.12 * h.y : 0.26 + 0.12 * h.y;
    // foliage reaches the ground at the rim (thicket mantle, sagebrush mounds)
    float z = kind == 0u ? lerp(0.16, 0.80, top) * (0.75 + 0.45 * h.z) : lerp(0.06, 0.70, top) * (0.75 + 0.45 * h.z);
    return float4(r * cos(a), r * sin(a), min(z, 0.86), R);
}

// Length factor of one leaf (x) and area factor of all (y) when `k` of `full` leaves are drawn.
// The last fifth of the drawn leaves grow in, so nothing pops. The band closes toward the
// full count, where every leaf has its own size (twin: trees-broadleaf leaves.slang).
float2 leaf_lod(float rank, float k, float full)
{
    float band = min(0.2 * k, full - k);
    return float2(saturate((k - rank) / max(band, 1e-3)), full / (k - band * 2.0 / 3.0));
}

[shader("vertex")]
VOut near_vs(uint vid : SV_VulkanVertexID,
             [[vk::location(0)]] float4 pos_h, [[vk::location(1)]] float4 up_r,
             [[vk::location(2)]] float4 tint, [[vk::location(3)]] uint seed,
             [[vk::location(4)]] float full, [[vk::location(5)]] float drawn, [[vk::location(6)]] float closed,
             [[vk::location(7)]] float2 slope)
{
    VOut o;
    uint rank = vid / 6u;
    uint c = vid % 6u;
    uint corner = c < 3u ? c : (c == 3u ? 0u : c - 2u); // 0 1 2, 0 2 3
    uint kind = uint(tint.w + 0.5);
    float h = pos_h.w, r = up_r.w;
    float3 up = up_r.xyz;
    float3 ex = normalize(cross(float3(0.0, 0.0, 1.0), up));
    float3 ey = cross(up, ex);
    uint lobes = kind == 0u ? 11u : 17u;
    uint segs = kind == 0u ? 4u : 2u; // oak ramets are crooked
    uint stems = segs * lobes;
    // A far crown casts with its leaves alone (src/near.rs FAR_CASTER_LEAVES).
    uint e = F.sky_w.w == 1.0 && drawn < 60.0 ? rank + stems : rank;
    float3 h1 = rnd3(seed + e, 11u), h2 = rnd3(seed + e, 12u), h3 = rnd3(seed + e, 13u);
    float side = corner == 1u ? 1.0 : (corner == 3u ? -1.0 : 0.0);
    float3 sun = float3(dot(F.sun.xyz, ex), dot(F.sun.xyz, ey), dot(F.sun.xyz, up)); // crown frame
    float3 p; // crown frame, metres
    float3 n;
    float resolved = saturate(1.8 - 0.4 * sqrt(full / max(drawn, 1.0)));
    bool gone = float(rank) >= drawn;
    float3 eye = -float3(dot(pos_h.xyz, ex), dot(pos_h.xyz, ey), dot(pos_h.xyz, up)); // crown frame
    bool caster = F.sky_w.w > 0.5;
    // Where the neighbours are drawn by shrubs.surface (near_fade), they do not cast.
    float unmapped = kind == 0u ? smoothstep(110.0, 160.0, length(pos_h.xyz)) : smoothstep(60.0, 90.0, length(pos_h.xyz));
    if (caster)
        eye = sun * 1e4; // stems face the light
    o.light = float4(1.0, 1.0, 1.0, resolved);
    if (e < stems)
        o.light.xy = float2(lerp(0.9, 0.35 * lerp(1.0, 0.45, closed), unmapped), 0.45 * lerp(1.0, 0.45, closed)); // under the leaves
    if (e < stems && kind == 0u && F.winter.x > 0.5)
        o.light.xy = float2(1.0, 0.85); // no leaves above them
    if (e < stems)
    {
        // stems from the root over a shared bend to each lobe's centre; strips that face the
        // camera. Oak and maple: the lobes' boughs leave four shared, crooked ramets at the bend.
        uint k = e / segs, j = e % segs, half_n = segs / 2u;
        float4 lb = lobe(seed, k, lobes, kind);
        float3 tip = float3(lb.xy * r, lb.z * h);
        uint tk = kind == 0u ? k % 4u : k;
        float3 tl = lobe(seed, tk, lobes, kind).xyz * float3(r, r, h);
        float3 root = float3(tl.xy * (kind == 0u ? 0.45 : 0.18), -0.12);
        float3 hk = rnd3(seed + tk, 21u);
        float3 mid = lerp(root, float3(tl.xy, max(tl.z, 0.5 * h)), 0.5) + float3((hk.xy - 0.5) * 0.2 * r, 0.06 * h) - float3(tl.xy * 0.14, 0.0);
        float3 a = j <= half_n ? lerp(root, mid, float(j) / float(half_n)) : lerp(mid, tip, float(j - half_n) / float(half_n));
        float3 b = j + 1u <= half_n ? lerp(root, mid, float(j + 1u) / float(half_n)) : lerp(mid, tip, float(j + 1u - half_n) / float(half_n));
        if (kind == 0u)
        {
            // crooks at the inner nodes, from the trunk's hash up to the bend and the bough's above it
            float3 ja = rnd3(seed + (j <= 2u ? tk : k), 31u + j), jb = rnd3(seed + (j + 1u <= 2u ? tk : k), 32u + j);
            a.xy += (ja.xy - 0.5) * (j == 0u ? 0.0 : 0.10 * h);
            b.xy += (jb.xy - 0.5) * (j == 3u ? 0.0 : 0.10 * h);
        }
        float w0 = (kind == 0u ? 0.0065 : 0.0060) * h * (0.6 + 0.8 * hk.z);
        float wa = w0 * (j < half_n ? 1.0 - 0.3 * float(j) / float(half_n) : lerp(0.55, 0.2, float(j - half_n) / float(half_n)));
        float wb = w0 * (j < half_n ? 1.0 - 0.3 * float(j + 1u) / float(half_n) : lerp(0.55, 0.2, float(j + 1u - half_n) / float(half_n)));
        bool end = corner >= 2u;
        float sd = (corner == 1u || corner == 2u) ? 1.0 : -1.0;
        float3 ax = normalize(b - a);
        float3 across = normalize(cross(ax, normalize(eye - a)));
        p = (end ? b : a) + across * (sd * (end ? wb : wa));
        n = normalize(cross(across, ax) + 0.0001);
        n = dot(n, eye - a) < 0.0 ? -n : n;
        n = normalize(n + across * sd * 0.8);
        o.refl = (kind == 0u ? float3(0.145, 0.133, 0.117) : float3(0.080, 0.066, 0.052)) * (0.7 + 0.5 * hk.x);
        o.trans = float3(0.0, 0.0, 0.0);
        o.uv = float2(sd, end ? b.z : a.z); // y: metres up the stem
        o.light.z = kind == 0u ? 2.0 : 1.0;  // 2: scaly bark
        gone = float(k) >= drawn * 0.05 || (j < half_n && tk != k);
    }
    else
    {
        uint k = uint(h1.x * float(lobes)) % lobes;
        float4 lb = lobe(seed, k, lobes, kind);
        float3 u = sphere(h1.yz);
        if (u.z < -0.35 && h2.x < 0.6)
            u.z = -u.z; // light comes from above: thin undersides
        float3 q = float3(lb.xy, lb.z) + u * float3(lb.w, lb.w, lb.w * (kind == 0u ? 0.62 : 0.62)) * pow(0.25 + 0.75 * h2.x, 0.4);
        q.z = clamp(q.z, 0.03 + 0.05 * h2.y, 1.02);
        float3 seat = float3(q.xy * r, q.z * h);
        p = seat;
        gone = gone || dot(p - eye, p - eye) < 1.44; // no leaf against the lens
        float3 outw = normalize(u + float3(0.5 * q.xy, 0.35));
        float2 lod = leaf_lod(float(rank), drawn, full);
        float scale = sqrt(lod.y) * lod.x * (0.75 + 0.5 * h2.y);
        float3 along;
        float len, wid;
        float3 rv = sphere(h3.xy);
        if (kind == 0u)
        {
            // Gambel oak, bigtooth maple: broad lobed blades, 9 to 12 cm, facing the light
            along = normalize(rv + 0.4 * outw - 0.25 * float3(0.0, 0.0, 1.0));
            n = normalize(outw + 0.75 * sphere(h2.yz) + float3(0.0, 0.0, 0.35));
            len = 0.115; wid = 0.075;
        }
        else if (kind == 1u)
        {
            // sagebrush: tufts of narrow silver leaves standing off upright shoots
            along = normalize(0.55 * outw + float3(0.0, 0.0, 0.75) + 0.65 * rv);
            n = normalize(outw + 0.9 * sphere(h2.yz));
            len = 0.046; wid = 0.016;
        }
        else
        {
            // rubber rabbitbrush: broom of thread leaves and pale green stems
            along = normalize(0.45 * outw + float3(0.0, 0.0, 1.0) + 0.30 * rv);
            n = normalize(outw + 0.7 * sphere(h2.yz));
            len = 0.075; wid = 0.008;
            if (u.z > 0.0 && rnd3(seed + e, 14u).x < 0.75)
            {
                float2 bloom = rabbitbrush_bloom(floor(F.sun_w.w), frac(F.sun_w.w) * 10000.0 + dot(pos_h.xyz, up), rnd3(seed, 91u).x);
                wid = lerp(wid, 0.028, saturate(bloom.x + 0.6 * bloom.y));
                len = lerp(len, 0.045, saturate(bloom.x + 0.6 * bloom.y));
            }
        }
        along = normalize(along - n * dot(along, n));
        float3 across = cross(n, along);
        float t = corner == 0u ? 0.0 : (corner == 2u ? 1.0 : 0.5);
        // lobed blades fill a square the pixel shader cuts; the others are kites
        float2 cn = kind == 0u ? float2((corner == 1u || corner == 2u) ? 1.0 : -1.0, corner >= 2u ? 1.0 : 0.0) : float2(side, t);
        p += (along * ((cn.y - 0.4) * len) + across * (cn.x * 0.5 * wid)) * scale - float3(0.0, 0.0, 0.1 * len * cn.y * cn.y);
        n = normalize(n - across * (cn.x * 0.35));
        o.uv = cn;
        // Sun: path through this crown's ellipsoid, then the thicket around it. Flecks: twig-sized
        // patches are lit or shaded.
        float3 c0 = float3(0.0, 0.0, 0.46 * h), rr = float3(0.98 * r, 0.98 * r, 0.56 * h);
        float3 a = (p - c0) / rr, d = sun / rr;
        float A = dot(d, d), B = dot(a, d), C = min(dot(a, a) - 1.0, 0.0);
        float path = (-B + sqrt(max(B * B - A * C, 0.0))) / A;
        float zr = saturate(p.z / h);
        float clear = exp(-path * (kind == 0u ? 1.1 : 2.6)) * lerp(1.0, smoothstep(0.25, 0.95, zr + 0.25 * sun.z), closed);
        // near, the sun depth map holds the crowns' real shadows
        clear = lerp(sqrt(clear) * 0.4 + 0.6, clear, unmapped);
        float3 fk = floor(p * (kind == 0u ? 5.0 : 11.0));
        float fleck = 0.65 * rnd3(uint(int(fk.x) * 73856093 ^ int(fk.y) * 19349663 ^ int(fk.z) * 83492791), seed).x + 0.35 * h3.z;
        float lit = smoothstep(-0.18, 0.18, clear - (0.08 + 0.84 * fleck));
        o.light.x = lerp(clear, lit, 0.3 + 0.55 * resolved);
        float inside = saturate(dot(a, a));
        // steppe shrubs stand open to the sky, oak leaves shade each other
        o.light.y = (kind == 0u ? (0.25 + 0.75 * inside) * lerp(0.35, 1.0, zr) : (0.45 + 0.55 * inside) * lerp(0.55, 1.0, zr)) * lerp(1.0, lerp(0.35, 1.0, zr), closed);
        o.light.z = kind == 0u ? 0.0 : 1.0;
        bool leafless = F.winter.x > 0.5 && kind == 0u;
        bool kept = leafless && frac(h3.z * 61.0) < DEAD_LEAVES;
        float age = h3.z - 0.5;
        float3 t3 = tint.rgb * float3(1.0 + 0.35 * age, 1.0 + 0.16 * age, 1.0 - 0.2 * age) * (0.85 + 0.3 * h2.z);
        // leaf reflectance and transmittance measured per species (optics lane, docs/research/measured-optics.md)
        if (kind == 0u) { o.refl = float3(0.076, 0.095, 0.041) * t3; o.trans = float3(0.066, 0.092, 0.012) * t3; }
        else if (kind == 1u) { o.refl = float3(0.290, 0.310, 0.230) * t3; o.trans = float3(0.050, 0.060, 0.026) * t3; }
        else { o.refl = float3(0.155, 0.165, 0.095) * t3; o.trans = float3(0.050, 0.070, 0.016) * t3; }
        float elevation = frac(F.sun_w.w) * 10000.0 + dot(pos_h.xyz, up);
        float3 hp = rnd3(seed, 91u), hl = rnd3(seed + e, 14u);
        if (kind == 0u && !leafless)
        {
            // the season (ADR 0130); the crown's top leads
            AutumnLeaf fall = autumn_leaf(tint.w > 0.1 ? AUT_MAPLE : AUT_OAK, floor(F.sun_w.w), elevation, hp.x, hp.y, 0.7 * q.z - 0.35, hl); // q: the leaf's centre, one answer for all its corners
            o.refl = lerp(o.refl, fall.refl * (0.85 + 0.3 * h2.z), fall.turned);
            o.trans = lerp(o.trans, fall.trans, fall.turned);
            gone = gone || !fall.on;
            if (h2.z < 0.02 && fall.turned < 0.5)
                o.refl *= float3(1.7, 1.05, 0.6); // a few leaves turned
        }
        else if (kind == 2u && u.z > 0.0 && hl.x < 0.75)
        {
            // flower heads crown the shoots, then stand on as seed
            float2 bloom = rabbitbrush_bloom(floor(F.sun_w.w), elevation, hp.x);
            float3 head = hl.y < bloom.x ? RABBITBRUSH_GOLD : RABBITBRUSH_SEED;
            if (hl.y < bloom.x + bloom.y)
            {
                o.refl = head * (0.8 + 0.4 * h2.z);
                o.trans = head * 0.35;
            }
        }
        // Toward the handover (110 to 160 m) fewer, larger leaves shade each other too little: the
        // crown's level and hue go over to shrubs.surface's canopy (ADR 0122).
        if (kind == 0u)
        {
            float3 canopy = lerp(float3(1.0, 1.0, 1.0), float3(0.66, 0.62, 0.66), smoothstep(35.0, 130.0, length(pos_h.xyz)));
            o.refl *= canopy;
            o.trans *= canopy;
        }
        if (F.winter.x > 0.5)
        {
            if (kind == 1u)
                o.refl *= float3(0.86, 0.80, 0.80); // the overwintering leaves, duller
            else if (kind == 2u)
            {
                // cured heads and pale stems of last summer
                o.refl = float3(0.290, 0.240, 0.160) * (0.75 + 0.5 * h2.z);
                o.trans = float3(0.06, 0.047, 0.027);
            }
            else if (kept)
            {
                o.refl = float3(0.210, 0.145, 0.090) * (0.7 + 0.6 * h2.z);
                o.trans = float3(0.090, 0.055, 0.025);
                p = seat + (p - seat) * min(1.0, 1.4 / max(scale, 1e-3)); // never a few big ones for many small
            }
        }
        if (leafless && !kept)
        {
            // A bare crown: the same elements are shoots that leave the lobe's bough outward.
            // Fewer are drawn than leaves (two shoots for about five), wider with distance.
            float share = frac(h3.z * 17.0);
            float pxm = max(length(pos_h.xyz), 0.5) * F.sun.w;
            float want = caster ? 0.02 / TWIG_M : max(1.0, TWIG_MIN_PX * pxm / TWIG_M);
            want = clamp(want, 1.0, 40.0);
            gone = gone || share > 0.40 * min(lod.y / want, 1.0);
            float3 dir = normalize(0.75 * outw + 0.85 * rv + float3(0.0, 0.0, 0.45));
            float L = lerp(0.08, 0.26, h2.y) * clamp(h / 2.5, 0.5, 1.3);
            float3 foot = seat - dir * (0.6 * L);
            float3 across2 = normalize(cross(dir, normalize(eye - foot)) + 1e-5);
            across2 *= across2.z < 0.0 ? -1.0 : 1.0;
            float w0 = TWIG_M * lod.x * max(lod.y, want); // the same total width at any distance
            float held = saturate(1.4 * F.winter.z * (1.0 - 0.85 * F.winter.w) - 0.8 * h1.x * h2.y - 0.25 * h3.z);
            float ws = (caster ? 0.0 : 1.5) * w0 * held * saturate(1.0 - 1.1 * dir.z * dir.z);
            float2 kt = float2((corner == 1u || corner == 2u) ? 1.0 : -1.0, corner >= 2u ? 1.0 : 0.0);
            p = foot + dir * (kt.y * L) + across2 * (kt.x * 0.5 * (w0 + ws) * (kt.y > 0.5 ? 0.45 : 1.0) + 0.5 * ws);
            n = across2;
            o.uv = float2(kt.x, 1.0 - 2.0 * ws / max(w0 + ws, 1e-6));
            o.refl = float3(0.150, 0.125, 0.105) * (0.7 + 0.6 * h2.z) * (0.85 + 0.15 * tint.r);
            o.trans = float3(0.0);
            o.light = float4(lerp(1.0, clear, 0.25), lerp(o.light.y, 1.0, 0.65), 4.0, 1.0);
        }
        else if (kind != 0u && F.winter.z > 0.0)
        {
            // Evergreen sage and the brooms of rabbitbrush hold pads of snow on their tops.
            float held = F.winter.z * (1.0 - 0.85 * F.winter.w) * (kind == 1u ? 1.0 : 0.6);
            float3 pc = floor(p * 7.0);
            float pad = rnd3(uint(int(pc.x) * 73856093 ^ int(pc.y) * 19349663 ^ int(pc.z) * 83492791), seed + 9u).x;
            if (u.z > 0.25 + 0.5 * pad && saturate(1.5 * held - 0.7 * pad) > h2.x * 0.8)
            {
                o.refl = float3(0.93, 0.95, 0.96);
                o.trans = float3(0.0);
                o.light = float4(clear, max(o.light.y, 0.7), 5.0, resolved); // no leaf flecks on snow
                // a flat dab: neighbours merge into one pillow with one shape
                n = normalize(float3(0.8 * u.xy, 0.9) + 0.06 * sphere(h2.yz));
                float turn = TAU * h3.x;
                float2 dab = (cn - float2(0.0, 0.5)) * float2(0.5, 1.0);
                float3 da = normalize(cross(n, float3(cos(turn), sin(turn), 0.3)));
                p = seat + (da * dab.x + cross(n, da) * dab.y) * 0.075 * sqrt(lod.y) * lod.x + n * 0.012;
            }
        }
    }
    if (F.sky_w.w == 1.0 && kind != 0u)
        p *= float3(0.8, 0.8, 0.5); // the map's 0.25 m texels: a 1 m plant must not shade its own top
    p.z += dot(p.xy, slope) * lerp(1.0, 0.6, saturate(p.z / h)); // seated on the slope
    float3 w = pos_h.xyz + ex * p.x + ey * p.y + up * (p.z - F.winter.y);
    float hz = max(p.z, 0.0);
    // The crown bends as one, as in shrubs.slang: the wind is read at its root.
    float3 lean[2];
    [unroll] for (uint f = 0u; f < 2u; f++)
    {
        float2 air = wind_velocity(F.wind_field, pos_h.xyz, f, 0.4);
        lean[f] = (F.wind_field[0].xyz * air.x + F.wind_field[1].xyz * air.y) * (0.004 * hz * hz / (1.0 + 0.05 * length(air)));
    }
    float3 before = w + lean[1];
    w += lean[0];
    o.pos = gone ? float4(2.0, 2.0, 0.5, 1.0) : mul(F.view_proj, float4(w, 1.0));
    o.motion = object_motion(F.view_proj, w, before);
    o.wp = w;
    o.n = ex * n.x + ey * n.y + up * n.z;
    return o;
}

// Value noise in [0, 1] over the bark's plane (x across, y along).
float bark_noise(float2 q)
{
    float2 c = floor(q), f = q - c;
    f = f * f * (3.0 - 2.0 * f);
    uint2 u = uint2(int2(c) + 4096);
    float a = lerp(rnd3(u.x, u.y).x, rnd3(u.x + 1u, u.y).x, f.x);
    float b = lerp(rnd3(u.x, u.y + 1u).x, rnd3(u.x + 1u, u.y + 1u).x, f.x);
    return lerp(a, b, f.y);
}

struct FsOut
{
    float4 shade : SV_Target0;
    float2 motion : SV_Target1;
};

[shader("fragment")]
FsOut near_fs(VOut i)
{
    if (i.light.z < 0.5)
    {
        // lobed blade: 7 rounded lobes, sinuses halfway to the rib; far leaves lose the sinuses
        float y = i.uv.y, x = abs(i.uv.x);
        float env = pow(saturate(sin(3.14159 * (0.06 + 0.92 * y))), 0.65) * lerp(0.8, 1.12, y);
        float lobes = lerp(0.80, 0.70 + 0.32 * cos(TAU * (3.4 * y + 0.35 * x + 0.1)), i.light.w);
        if (x > env * lobes)
            discard;
    }
    float3 v = -normalize(i.wp);
    float3 n = normalize(i.n);
    float3 l = F.sun.xyz;
    if (i.light.z > 3.5)
    {
        // Round bare shoot with snow on its upper side (uv.y: where the snow starts), or a pad.
        bool pad = i.light.z > 4.5;
        float x = pad ? 0.0 : i.uv.x;
        float3 f = normalize(v - n * dot(v, n));
        float3 nr = pad ? n : normalize(f * sqrt(saturate(1.0 - 0.9 * x * x)) + n * (0.95 * x));
        bool white = pad || x > i.uv.y;
        float3 rho = white ? float3(0.93, 0.95, 0.96) : i.refl;
        float nt = dot(nr, l);
        float3 dl = F.sun_w.rgb * i.light.x * rho * (white ? 0.8 * saturate(nt) + 0.15 : saturate(nt));
        float3 round_sky = (F.sky_w.rgb + (F.winter.y > 0.0 ? 0.35 : 0.08) * F.sun_w.rgb * 0.5) * i.light.y * rho * 0.8;
        float3 s2 = dl + round_sky;
        FsOut bare;
        bare.shade = float4(s2, 1.0 + saturate(dot(dl, float3(0.25, 0.6, 0.15)) / max(dot(s2, float3(0.25, 0.6, 0.15)), 1e-8)));
        bare.motion = i.motion;
        return bare;
    }
    n = dot(n, v) < 0.0 ? -n : n;
    float nl = dot(n, l);
    float rib = i.light.z < 0.5 ? i.light.w * (1.0 - smoothstep(0.03, 0.12, abs(i.uv.x))) : 0.0;
    float3 refl = i.refl * (1.0 + 0.35 * rib);
    float3 trans = i.trans * (1.0 - 0.5 * rib);
    float sun_in = i.light.x;
    if (i.light.z > 1.5)
    {
        // long uneven ridges with dark furrows between them, prefiltered to their mean
        float2 q = float2(i.uv.x * 4.6, i.uv.y * 12.0);
        q.x += 0.9 * bark_noise(q * float2(0.4, 1.7) + 31.0);
        float ridge = 0.65 * bark_noise(q) + 0.35 * bark_noise(q * float2(2.3, 3.1) + 11.0);
        float near_k = saturate(1.5 - 1.2 * fwidth(q.x));
        refl *= lerp(0.80, 0.48 + 0.72 * smoothstep(0.2, 0.75, ridge), near_k);
        // the sun reaches a stem through the leaves as flecks a hand wide, not as a glow
        float2 fq = float2(i.uv.x * 0.8, i.uv.y * 8.0);
        float fleck = 0.6 * bark_noise(fq + 57.0) + 0.4 * bark_noise(fq * 2.1 + 83.0);
        sun_in = lerp(sun_in, smoothstep(-0.10, 0.10, sun_in - (0.15 + 0.75 * fleck)), saturate(1.5 - 1.2 * fwidth(fq.y)));
    }
    float3 hv = normalize(l + v);
    float nh = saturate(dot(n, hv));
    float spec = 0.045 * pow(nh, 18.0) * saturate(nl) * (i.light.z < 0.5 ? 1.0 : 0.35);
    float3 direct = F.sun_w.rgb * sun_in * (refl * saturate(nl) + trans * saturate(-nl) + spec);
    // light that already met leaves: greener, reaches into the shade
    float3 rt = refl + trans;
    float3 inner = F.sun_w.rgb * (1.0 - 0.75 * sun_in) * i.light.y * rt * rt * 0.9;
    float3 sky = F.sky_w.rgb * i.light.y * (rt * (abs(i.light.z - 1.0) < 0.5 ? 1.15 : 0.75) + 0.02) + F.sun_w.rgb * 0.05 * refl * (1.0 - 0.5 * i.light.y);
    direct += inner;
    float3 sum = direct + sky;
    float3 yy = float3(0.25, 0.6, 0.15);
    FsOut o;
    o.shade = float4(sum, 1.0 + saturate(dot(direct, yy) / max(dot(sum, yy), 1e-8)));
    o.motion = i.motion;
    return o;
}
