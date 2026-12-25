// shrubs.near (src/near.rs, ADR 0095): crowns of the shrub lattice near the camera as stems and
// single leaves, from the vertex index alone. Six vertices per element: the first elements are
// stems from the root to the foliage lobes, the rest leaves on the lobes' shells, in hash order,
// so drawing the first k of them at sqrt(full / k) times the size keeps the leaf area.
// Output: trees_broadleaf.surface units, rgb shade, a = 1 + direct share.

#include "../../procgen-core/shaders/procgen.slang"
#include "../../plant-motion/shaders/sway.slang"

struct Frame
{
    float4x4 view_proj; // camera-relative ECEF -> clip
    float4 sun;         // direction (ECEF); w radians per pixel
    float4 sun_w;
    float4 sky_w;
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
    nointerpolation float4 light : LIGHT;  // sun reaching the leaf, sky access, shape (0 lobed, 1 plain), resolved
    float2 motion : MOTION;                // NDC, this frame to the last (vis.motion)
};

static const float TAU = 6.2831853;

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

[shader("vertex")]
VOut near_vs(uint vid : SV_VulkanVertexID,
             [[vk::location(0)]] float4 pos_h, [[vk::location(1)]] float4 up_r,
             [[vk::location(2)]] float4 tint, [[vk::location(3)]] uint seed,
             [[vk::location(4)]] float full, [[vk::location(5)]] float drawn, [[vk::location(6)]] float closed)
{
    VOut o;
    uint e = vid / 6u;
    uint c = vid % 6u;
    uint corner = c < 3u ? c : (c == 3u ? 0u : c - 2u); // 0 1 2, 0 2 3
    uint kind = uint(tint.w + 0.5);
    float h = pos_h.w, r = up_r.w;
    float3 up = up_r.xyz;
    float3 ex = normalize(cross(float3(0.0, 0.0, 1.0), up));
    float3 ey = cross(up, ex);
    uint lobes = kind == 0u ? 11u : 17u;
    uint stems = 2u * lobes;
    float3 h1 = rnd3(seed + e, 11u), h2 = rnd3(seed + e, 12u), h3 = rnd3(seed + e, 13u);
    float side = corner == 1u ? 1.0 : (corner == 3u ? -1.0 : 0.0);
    float3 sun = float3(dot(F.sun.xyz, ex), dot(F.sun.xyz, ey), dot(F.sun.xyz, up)); // crown frame
    float3 p; // crown frame, metres
    float3 n;
    float resolved = saturate(1.8 - 0.4 * sqrt(full / max(drawn, 1.0)));
    bool gone = float(e) >= drawn;
    o.light = float4(1.0, 1.0, 1.0, resolved);
    if (e < stems)
        o.light.xy = float2(0.35, 0.45) * lerp(1.0, 0.45, closed); // under the leaves
    if (e < stems)
    {
        // stems: root, bend, lobe centre; strips that face the camera
        uint k = e / 2u;
        bool upper = (e & 1u) == 1u;
        float4 lb = lobe(seed, k, lobes, kind);
        float3 tip = float3(lb.xy * r, lb.z * h);
        float3 root = float3(tip.xy * 0.18, -0.12);
        // both halves share the bend: its jitter comes from the lobe, not the element
        float3 hk = rnd3(seed + k, 21u);
        float3 mid = lerp(root, tip, 0.5) + float3((hk.xy - 0.5) * 0.2 * r, 0.06 * h) - float3(tip.xy * 0.14, 0.0);
        float3 a = upper ? mid : root, b = upper ? tip : mid;
        float w0 = (kind == 0u ? 0.0055 : 0.0060) * h * (0.6 + 0.8 * hk.z);
        float wa = upper ? 0.7 * w0 : w0, wb = upper ? 0.35 * w0 : 0.7 * w0;
        bool end = corner >= 2u;
        float sd = (corner == 1u || corner == 2u) ? 1.0 : -1.0;
        float3 cam = -float3(dot(pos_h.xyz, ex), dot(pos_h.xyz, ey), dot(pos_h.xyz, up));
        float3 ax = normalize(b - a);
        float3 across = normalize(cross(ax, normalize(cam - a)));
        p = (end ? b : a) + across * (sd * (end ? wb : wa));
        n = normalize(cross(across, ax) + 0.0001);
        n = dot(n, cam - a) < 0.0 ? -n : n;
        n = normalize(n + across * sd * 0.8);
        o.refl = (kind == 0u ? float3(0.085, 0.077, 0.066) : float3(0.080, 0.066, 0.052)) * (0.7 + 0.5 * hk.x);
        o.trans = float3(0.0, 0.0, 0.0);
        o.uv = float2(sd, end ? 1.0 : 0.0);
        o.light.z = 1.0;
        gone = float(k) >= drawn * 0.05;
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
        p = float3(q.xy * r, q.z * h);
        float3 outw = normalize(u + float3(0.5 * q.xy, 0.35));
        float grow = drawn >= full ? 1.0 : saturate((drawn - float(e)) / (0.2 * drawn));
        float scale = (drawn >= full ? 1.0 : sqrt(full / (0.867 * drawn))) * grow * (0.75 + 0.5 * h2.y);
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
        float3 fk = floor(p * (kind == 0u ? 5.0 : 11.0));
        float fleck = 0.65 * rnd3(uint(int(fk.x) * 73856093 ^ int(fk.y) * 19349663 ^ int(fk.z) * 83492791), seed).x + 0.35 * h3.z;
        float lit = smoothstep(-0.18, 0.18, clear - (0.08 + 0.84 * fleck));
        o.light.x = lerp(clear, lit, 0.3 + 0.55 * resolved);
        float inside = saturate(dot(a, a));
        o.light.y = (0.25 + 0.75 * inside) * lerp(0.35, 1.0, zr) * lerp(1.0, lerp(0.35, 1.0, zr), closed);
        o.light.z = kind == 0u ? 0.0 : 1.0;
        float age = h3.z - 0.5;
        float3 t3 = tint.rgb * float3(1.0 + 0.35 * age, 1.0 + 0.16 * age, 1.0 - 0.2 * age) * (0.85 + 0.3 * h2.z);
        // canopy means are the shader shrubs.slang's hue; a leaf reflects about twice its canopy
        if (kind == 0u) { o.refl = float3(0.074, 0.096, 0.028) * t3; o.trans = float3(0.064, 0.092, 0.014) * t3; }
        else if (kind == 1u) { o.refl = float3(0.250, 0.272, 0.200) * t3; o.trans = float3(0.050, 0.060, 0.026) * t3; }
        else { o.refl = float3(0.150, 0.195, 0.080) * t3; o.trans = float3(0.050, 0.070, 0.016) * t3; }
        if (h2.z < 0.02)
            o.refl *= float3(1.7, 1.05, 0.6); // a few leaves turned
    }
    float3 w = pos_h.xyz + ex * p.x + ey * p.y + up * p.z;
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
    gone = gone || dot(w, w) < 0.36; // nothing against the lens
    o.pos = gone ? float4(2.0, 2.0, 0.5, 1.0) : mul(F.view_proj, float4(w, 1.0));
    o.motion = object_motion(F.view_proj, w, before);
    o.wp = w;
    o.n = ex * n.x + ey * n.y + up * n.z;
    return o;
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
    n = dot(n, v) < 0.0 ? -n : n;
    float nl = dot(n, l);
    float rib = i.light.z < 0.5 ? i.light.w * (1.0 - smoothstep(0.03, 0.12, abs(i.uv.x))) : 0.0;
    float3 refl = i.refl * (1.0 + 0.35 * rib);
    float3 trans = i.trans * (1.0 - 0.5 * rib);
    float3 hv = normalize(l + v);
    float nh = saturate(dot(n, hv));
    float spec = 0.045 * pow(nh, 18.0) * saturate(nl) * (i.light.z < 0.5 ? 1.0 : 0.35);
    float3 direct = F.sun_w.rgb * i.light.x * (refl * saturate(nl) + trans * saturate(-nl) + spec);
    // light that already met leaves: greener, reaches into the shade
    float3 rt = refl + trans;
    float3 inner = F.sun_w.rgb * (1.0 - 0.75 * i.light.x) * i.light.y * rt * rt * 0.9;
    float3 sky = F.sky_w.rgb * i.light.y * (rt * 0.75 + 0.02) + F.sun_w.rgb * 0.05 * refl * (1.0 - 0.5 * i.light.y);
    direct += inner;
    float3 sum = direct + sky;
    float3 yy = float3(0.25, 0.6, 0.15);
    FsOut o;
    o.shade = float4(sum, 1.0 + saturate(dot(direct, yy) / max(dot(sum, yy), 1e-8)));
    o.motion = i.motion;
    return o;
}
