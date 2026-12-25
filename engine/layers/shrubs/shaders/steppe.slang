// shrubs.steppe (src/steppe.rs, ADR 0126): grown shrubs (src/grow.rs) from the vertex index
// alone, six vertices per leaf or piece of wood. Sun and sky reach every leaf through the
// plant's own leaf area density. Output: trees_broadleaf.surface units, rgb shade,
// a = 1 + direct share.

#include "../../procgen-core/shaders/procgen.slang"
#include "../../plant-motion/shaders/sway.slang"

struct Frame
{
    float4x4 view_proj; // camera-relative ECEF -> clip
    float4 sun;         // direction (ECEF); w radians per pixel
    float4 sun_w;       // w individuals in the density atlas
    float4 sky_w;       // w 1: drawing the trees' sun depth map
    float4 wind_field[WIND_ROWS]; // layers/wind
    float4 season[16];  // per leaf type: share present, share turned
};
struct Arch
{
    float4 size;  // radius, height, density at texel 1, species
    uint4 range;  // first leaf, leaves, first wood, pieces
};
struct Leaf
{
    float3 p;
    uint dir, n, size, info, pad;
};
struct Seg
{
    float3 a;
    float ra;
    float3 b;
    float rb;
    uint ta, tb;
    float along;
    uint info;
};
[[vk::binding(0, 0)]] ConstantBuffer<Frame> F;
[[vk::binding(1, 0)]] StructuredBuffer<Arch, ScalarDataLayout> archs;
[[vk::binding(2, 0)]] StructuredBuffer<Leaf, ScalarDataLayout> leaves;
[[vk::binding(3, 0)]] StructuredBuffer<Seg, ScalarDataLayout> segs;
[[vk::binding(4, 0)]] Texture3D<float> density;
[[vk::binding(5, 0)]] SamplerState lin;

static const float TAU = 6.2831853;
static const float GRID = 20.0;      // src/grow.rs GRID
static const float BOX = 1.15;       // src/grow.rs BOX
// The sun map has 0.25 m texels and trees read it too: a 1 m plant must not shade its own top.
static const float3 CASTER_SQUASH = float3(0.85, 0.85, 0.5);
// Their fine sun map (ADR 0135) resolves a plant: drawn in its own shape, wood 0.6 texels or wider.
static const float FINE_TEXEL_M = 56.0 / 2048.0;
static const uint LITTER = 15u;      // src/grow.rs leaf::LITTER
static const uint SHRED = 14u;       // src/grow.rs leaf::SHRED

// Leaf reflectance and transmittance (linear Rec.709), optics lane's measured table
// (docs/research/measured-optics.md): sagebrush Montana, rabbitbrush splib07, snowberry CABO.
// Bitterbrush, serviceberry: green shrub leaves of the same table, UNVERIFIED for the species.
static const float3 REFL[16] = {
    float3(0.288, 0.307, 0.228), float3(0.170, 0.190, 0.105), float3(0.075, 0.098, 0.044), float3(0.060, 0.092, 0.034),
    float3(0.066, 0.098, 0.038), float3(0.330, 0.300, 0.110), float3(0.290, 0.185, 0.095), float3(0.720, 0.460, 0.020),
    float3(0.460, 0.400, 0.300), float3(0.620, 0.540, 0.180), float3(0.560, 0.380, 0.370), float3(0.720, 0.720, 0.660),
    float3(0.760, 0.760, 0.700), float3(0.240, 0.045, 0.060), float3(0.215, 0.170, 0.125), float3(0.190, 0.150, 0.110) };
static const float3 TRANS[16] = {
    float3(0.050, 0.060, 0.026), float3(0.050, 0.070, 0.016), float3(0.040, 0.060, 0.006), float3(0.076, 0.103, 0.004),
    float3(0.070, 0.096, 0.004), float3(0.080, 0.080, 0.010), float3(0.050, 0.030, 0.010), float3(0.180, 0.110, 0.000),
    float3(0.120, 0.100, 0.070), float3(0.160, 0.130, 0.020), float3(0.200, 0.110, 0.100), float3(0.060, 0.060, 0.050),
    float3(0.180, 0.180, 0.150), float3(0.010, 0.000, 0.000), float3(0.030, 0.022, 0.014), float3(0.010, 0.007, 0.004) };
// Dead leaves held inside the crown (optics lane's estimate, 24 Dec). A clean leaf alone makes a crown
// bluer and greener than the whole crowns measured in Rush Valley, Utah (0.094 0.078 0.049).
static const float3 DEAD = float3(0.20, 0.14, 0.08);
static const float DEAD_IN[5] = { 0.50, 0.35, 0.40, 0.15, 0.15 }; // share of the leaves no sky reaches, UNVERIFIED
// The leaf's lower side over its upper side (bitterbrush and serviceberry are pale below).
static const float UNDER[16] = { 1.05, 1.0, 1.7, 1.35, 1.4, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.8, 1.0 };
// Colour a leaf turns to.
static const float3 TURNED[16] = {
    float3(0.24, 0.22, 0.15), float3(0.26, 0.21, 0.09), float3(0.17, 0.11, 0.05), float3(0.30, 0.23, 0.06),
    float3(0.34, 0.15, 0.04), float3(0.290, 0.185, 0.095), float3(0.29, 0.185, 0.095), float3(0.46, 0.38, 0.26),
    float3(0.46, 0.40, 0.30), float3(0.4, 0.3, 0.2), float3(0.4, 0.3, 0.2), float3(0.5, 0.45, 0.35),
    float3(0.5, 0.45, 0.35), float3(0.040, 0.020, 0.045), float3(0.215, 0.170, 0.125), float3(0.2, 0.2, 0.2) };
// Share of its box a cut leaf fills (whole leaves are kites, one half).
static const float FILL[16] = { 0.64, 0.80, 0.58, 0.72, 0.76, 0.76, 0.76, 0.72, 0.72, 0.62, 0.72, 0.785, 0.62, 0.785, 0.66, 0.7 };

struct VOut
{
    float4 pos : SV_Position;
    float3 n : NRM;
    float3 wp : WP;
    float2 uv : UV;                       // x across (-1 to 1), y along (0 to 1; wood: metres)
    nointerpolation float3 refl : REFL;
    nointerpolation float3 trans : TRANS;
    nointerpolation float4 light : LIGHT; // sun reaching it, sky access, height in the plant, type
    nointerpolation float4 more : MORE;   // underside factor, hash, width (m), closeness
    float3 across : ACROSS;
    float2 motion : MOTION;               // NDC, this frame to the last (vis.motion)
};

float3 snorm(uint v)
{
    int3 q = int3(int(v << 22u) >> 22, int(v << 12u) >> 22, int(v << 2u) >> 22);
    return float3(q) / 511.0;
}
float3 rnd3(uint a, uint b) { return float3(pcg3d(uint3(a, b, a ^ 0x5bd1e995u)) >> 8u) / 16777216.0; }

// The plant's frame on the ground: x, y turned by its yaw, z up.
struct Place
{
    float3 ex, ey, up;
    float3 scale; // radial, radial, height
};
Place place_of(float4 pos, float4 up_r, float4 rot)
{
    Place q;
    q.up = up_r.xyz;
    float3 e = normalize(cross(float3(0.0, 0.0, 1.0), q.up));
    float3 f = cross(q.up, e);
    q.ex = e * rot.x + f * rot.y;
    q.ey = f * rot.x - e * rot.y;
    q.scale = float3(up_r.w, up_r.w, pos.w);
    return q;
}
float3 to_world(Place q, float3 v) { return q.ex * v.x + q.ey * v.y + q.up * v.z; }
float3 to_plant(Place q, float3 v) { return float3(dot(v, q.ex), dot(v, q.ey), dot(v, q.up)); }

// Optical depth from p (nominal plant metres) toward l (plant frame, unit in world metres),
// as Plant::depth. thick: leaf area per volume relative to the nominal plant.
float path_depth(uint arch, float3 p, float3 l, float3 scale, float thick)
{
    Arch a = archs[arch];
    float3 inv = 1.0 / (float3(2.0 * a.size.x, 2.0 * a.size.x, a.size.y) * BOX);
    float3 d = l / scale;
    float end = 1.6 * max(a.size.x * scale.x, a.size.y * scale.z);
    float t = 0.02 * end, sum = 0.0;
    for (uint i = 0u; i < 9u; i++)
    {
        float dt = 0.055 * end + 0.32 * t;
        float3 c = (p + d * (t + 0.5 * dt)) * inv + float3(0.5, 0.5, 0.0);
        float inside = all(c > 0.0) && all(c < 1.0) ? 1.0 : 0.0;
        c.z = (float(arch) + clamp(c.z, 0.5 / GRID, 1.0 - 0.5 / GRID)) / F.sun_w.w;
        sum += density.SampleLevel(lin, c, 0.0) * inside * dt;
        t += dt;
    }
    return 0.5 * sum * a.size.z * thick;
}

// As near.slang: length factor of one leaf (x) and area factor of all (y) at k of full leaves.
float2 leaf_lod(float rank, float k, float full)
{
    float band = min(0.2 * k, full - k);
    return float2(saturate((k - rank) / max(band, 1e-3)), full / (k - band * 2.0 / 3.0));
}

// Lean of a point z metres up (this frame, the last), as near.slang: the wind is read at the
// plant's root. Under a tenth of a pixel past 60 m.
void lean_of(float3 root, float z, out float3 now, out float3 before)
{
    now = before = float3(0.0, 0.0, 0.0);
    if (dot(root, root) < 3600.0)
    {
        float hz = max(z, 0.0), k = 0.004 * hz * hz * (1.0 - smoothstep(40.0, 60.0, length(root)));
        float2 a = wind_velocity(F.wind_field, root, 0u, 0.4), b = wind_velocity(F.wind_field, root, 1u, 0.4);
        now = (F.wind_field[0].xyz * a.x + F.wind_field[1].xyz * a.y) * (k / (1.0 + 0.05 * length(a)));
        before = (F.wind_field[0].xyz * b.x + F.wind_field[1].xyz * b.y) * (k / (1.0 + 0.05 * length(b)));
    }
}

// A vertex of a triangle that is not drawn: most of a plant's last level, so before the light.
VOut dropped()
{
    VOut o = (VOut)0;
    o.pos = float4(2.0, 2.0, 0.5, 1.0);
    return o;
}

struct Out
{
    float4 shade : SV_Target0;
    float2 motion : SV_Target1;
};
Out out_of(float4 c, float2 motion)
{
    Out o;
    o.shade = c;
    o.motion = motion;
    return o;
}

[shader("vertex")]
VOut leaf_vs(uint vid : SV_VulkanVertexID,
             [[vk::location(0)]] float4 pos, [[vk::location(1)]] float4 up_r,
             [[vk::location(2)]] float4 tint, [[vk::location(3)]] float4 rot, [[vk::location(4)]] uint4 id)
{
    VOut o;
    uint corner = vid % 4u;
    Arch a = archs[id.y];
    Leaf l = leaves[vid / 4u];
    float e = float(vid / 4u - a.range.x);
    float full = tint.w, drawn = rot.z;
    uint kind = l.info & 15u;
    float sky = float((l.info >> 8u) & 255u) / 255.0;
    float3 h = rnd3(l.info >> 16u, id.x);
    Place q = place_of(pos, up_r, rot);
    float2 season = F.season[kind].xy;
    bool caster = F.sky_w.w > 0.5;
    bool gone = e >= min(drawn, full) || h.x >= season.x;
    if (gone)
        return dropped();

    float3 p = l.p * q.scale;            // plant frame, world metres
    float3 along = snorm(l.dir), n = snorm(l.n);
    float len = float(l.size & 0xffffu) / 8000.0, wid = float(l.size >> 16u) / 8000.0;
    // a thinned plant keeps its leaf area; survivors grow wider first, so thread leaves
    // become tufts, not spears
    float2 lod = leaf_lod(e, min(drawn, full), full);
    float s2 = lod.y, grow = lod.x;
    float aspect = max(wid / len, 1e-3);
    float even = saturate(0.5 * log2(max(s2, 1.0)) / 3.0); // 1 when each stands for 64
    float L = len * sqrt(s2) * pow(aspect / 0.55, 0.5 * even * step(aspect, 0.55));
    float W = len * wid * s2 / L;
    L *= grow;
    W *= grow;
    bool cut = id.z == 1u && !caster;
    if (!cut)
        W *= 2.0 * FILL[kind];
    float3 across = cross(n, along);
    float t = corner == 0u ? 0.0 : (corner == 2u ? 1.0 : 0.52);
    float edge = corner == 1u ? 1.0 : (corner == 3u ? -1.0 : 0.0);
    float2 cn = cut ? float2((corner == 1u || corner == 2u) ? 1.0 : -1.0, corner >= 2u ? 1.0 : 0.0) : float2(edge, t);
    float bow = kind == SHRED ? 0.22 : 0.12;
    p += along * (cn.y * L) + across * (cn.x * 0.5 * W) - n * (bow * L * cn.y * cn.y);
    float3 nn = normalize(n - across * (cn.x * 0.30) + along * (2.0 * bow * (cn.y - 0.5)));
    o.uv = cn;

    float3 sun = to_plant(q, F.sun.xyz);
    float3 local = l.p;
    float thick = full / (float(a.range.y) * q.scale.x * q.scale.y * q.scale.z);
    float zr = saturate(l.p.z / a.size.y);
    float clear = caster ? 1.0 : exp(-path_depth(id.y, local, sun, q.scale, thick));
    // near, a leaf is in the sun or in a leaf's shadow; far, it stands for many
    float3 fk = floor(l.p * 24.0);
    float u = 0.55 * rnd3(uint(int(fk.x) * 73856093 ^ int(fk.y) * 19349663 ^ int(fk.z) * 83492791), id.x).x + 0.45 * h.y;
    float lit = smoothstep(-0.16, 0.16, clear - (0.07 + 0.86 * u));
    // one drawn leaf stands for s2: it keeps their mean and 1/sqrt(s2) of one leaf's deviation
    float dev = 1.0 / sqrt(max(s2, 1.0));
    // the leaves it stands for are spread over its patch of the crown, most of them outside:
    // they take the light of a smooth dome, not of one point between two shoots
    float3 dome = normalize(float3(l.p.xy / a.size.x, 1.6 * (zr - 0.40)));
    float side = 0.5 + 0.5 * dot(dome, sun);
    float smooth_sun = lerp(0.06, 0.80, side * side) * lerp(0.55, 1.0, zr);
    float open = pow(sky, thick > 0.0 ? clamp(thick, 0.6, 1.8) : 1.0);
    float far = 0.85 * (1.0 - dev);
    o.light = float4(lerp(lerp(clear, lit, 0.85 * dev), smooth_sun, far), lerp(open, 0.35 + 0.50 * zr, far), zr, float(kind));

    float turn = saturate((season.y * 1.3 - h.z) * 4.0);
    float age = h.y - 0.5;
    float3 tone = tint.rgb * lerp(1.0, float3(1.0 + 0.30 * age, 1.0 + 0.16 * age, 1.0 - 0.10 * age) * (0.80 + 0.40 * h.z), dev);
    o.refl = lerp(REFL[kind], TURNED[kind], turn) * tone;
    o.trans = lerp(TRANS[kind], TURNED[kind] * 0.4, turn) * tone;
    if (kind < 5u)
    {
        // the share falls from the shaded inside to the lit shoot tips
        float inner = 1.0 - smoothstep(0.10, 0.75, sky);
        float dead = 0.03 + DEAD_IN[kind] * inner;
        float is_dead = lerp(dead, frac(h.y * 61.7 + h.x * 13.3) < dead ? 1.0 : 0.0, dev);
        o.refl = lerp(o.refl, DEAD * tone, is_dead);
        o.trans *= 1.0 - 0.8 * is_dead;
    }
    o.more = float4(UNDER[kind], h.y, W, dev);
    if (F.sky_w.w == 1.0)
        p *= CASTER_SQUASH;
    float3 lean, lean0, still = pos.xyz + to_world(q, p);
    lean_of(pos.xyz, p.z, lean, lean0);
    float3 w = still + lean;
    o.motion = object_motion(F.view_proj, w, still + lean0);
    gone = !caster && dot(w, w) < 0.0225; // no leaf against the lens
    o.pos = gone ? float4(2.0, 2.0, 0.5, 1.0) : mul(F.view_proj, float4(w, 1.0));
    o.wp = w;
    o.n = to_world(q, nn);
    o.across = to_world(q, across);
    return o;
}

float3 light_leaf(VOut i, float3 n, float3 refl, float3 trans, float relief, float dev, out float direct_share)
{
    float3 v = -normalize(i.wp);
    float3 l = F.sun.xyz;
    float nl = dot(n, l);
    // mean cosine on the lit and on the far side of the leaves seen, for leaves facing every way
    // equally (Lambert spheres; a: angle between sun and eye)
    float ca = clamp(dot(l, v), -1.0, 1.0), a = acos(ca), sa = sqrt(1.0 - ca * ca);
    float front = lerp(0.2122 * (sa + (3.14159 - a) * ca), saturate(nl), dev);
    float back = lerp(0.2122 * (sa - a * ca), saturate(-nl), dev);
    float3 hv = normalize(l + v);
    float gloss = i.light.w < 0.5 ? 0.015 : (i.light.w < 4.5 ? 0.035 : 0.01);
    float spec = gloss * pow(saturate(dot(n, hv)), 14.0) * saturate(nl);
    float3 direct = F.sun_w.rgb * i.light.x * relief * (refl * front + trans * back + spec * dev);
    // light that already met leaves and the pale ground reaches into the shade
    float3 rt = refl + trans;
    float open = i.light.y;
    float3 inner = F.sun_w.rgb * (1.0 - 0.7 * i.light.x) * (0.15 + 0.85 * open) * rt * rt * 0.55;
    float3 soil = float3(0.20, 0.16, 0.115) * F.sun_w.rgb * 0.30 * (1.0 - 0.75 * i.light.z) * (0.35 + 0.65 * open) * rt * 0.5;
    // sky seen past the leaves, sky light handed on by leaves (they absorb only half), and off the ground
    float3 sky = F.sky_w.rgb * relief * rt * ((0.22 + 0.78 * open) + float3(0.20, 0.16, 0.115) * (1.0 - 0.75 * i.light.z));
    direct += inner + soil;
    float3 sum = direct + sky;
    float3 yy = float3(0.25, 0.6, 0.15);
    direct_share = saturate(dot(direct, yy) / max(dot(sum, yy), 1e-8));
    return sum;
}

float4 shade(VOut i, float rib)
{
    float3 v = -normalize(i.wp);
    float3 n = normalize(i.n);
    bool below = dot(n, v) < 0.0;
    n = below ? -n : n;
    float3 refl = i.refl * (below ? i.more.x : 1.0) * (1.0 + 0.25 * rib);
    float share;
    float3 c = light_leaf(i, n, refl, i.trans * (1.0 - 0.4 * rib), 1.0, i.more.w, share);
    return float4(c, 1.0 + share);
}

[shader("fragment")]
[earlydepthstencil]
Out leaf_fs(VOut i)
{
    return out_of(shade(i, 0.0), i.motion);
}

// Outline of each leaf in its box; negative inside is not needed, only the test.
bool outside(uint kind, float2 uv, float h)
{
    float x = uv.x, ax = abs(uv.x), y = uv.y;
    if (kind == 0u || kind == 2u)
    {
        // wedge with three rounded teeth (Artemisia tridentata, Purshia tridentata)
        float deep = kind == 0u ? 0.17 : 0.26;
        float half_w = lerp(0.26, 1.0, smoothstep(0.0, 0.88, y));
        float tip = 1.0 - deep * (1.0 - pow(abs(cos(4.712 * x)), 0.6)) - 0.10 * ax * ax;
        return ax > half_w || y > tip;
    }
    if (kind == 1u)
        return ax > min(1.0, 5.0 * (1.0 - y) + 0.1);
    if (kind == 3u || kind == 4u)
    {
        // oval; round with teeth above the middle
        float yy = saturate((y - 0.08) / 0.92);
        float w = pow(saturate(sin(3.14159 * pow(yy, kind == 4u ? 0.85 : 0.92))), kind == 4u ? 0.50 : 0.62);
        if (kind == 4u)
            w *= 1.0 - 0.10 * step(0.45, yy) * abs(frac(yy * 9.0) - 0.5) * 2.0;
        return ax > max(w, 0.09 * step(y, 0.12));
    }
    if (kind == 7u || kind == 8u || kind == 10u || kind == 5u || kind == 6u)
        return ax > 0.35 + 0.65 * sin(3.14159 * min(y * 0.8 + 0.1, 0.9));
    if (kind == LITTER)
        return ax > sin(3.14159 * min(0.08 + 0.9 * y, 0.98)) * (0.75 + 0.25 * sin(9.0 * y + 40.0 * h));
    if (kind == SHRED)
        return ax > (0.55 + 0.45 * abs(sin(31.0 * y + 40.0 * h))) * min(1.0, 4.0 * (1.0 - y) + 0.15);
    float2 q = float2(x, 2.0 * y - 1.0);
    float r = length(q);
    if (kind == 9u || kind == 12u) // five petals
        return r > 0.62 + 0.38 * cos(5.0 * atan2(q.y, q.x) + 6.0 * h);
    return r > 1.0; // berries
}

[shader("fragment")]
Out shape_fs(VOut i)
{
    uint kind = uint(i.light.w + 0.5);
    if (outside(kind, i.uv, i.more.y))
        discard;
    if (kind == 11u || kind == 13u)
    {
        // berries are balls
        float3 v = -normalize(i.wp);
        float3 e = normalize(i.across - v * dot(i.across, v)), f = cross(v, e);
        float2 q = float2(i.uv.x, 2.0 * i.uv.y - 1.0);
        i.n = e * q.x + f * q.y + v * sqrt(saturate(1.0 - dot(q, q)));
    }
    float fw = fwidth(i.uv.x);
    float rib = (kind == 3u || kind == 4u) ? 1.0 - smoothstep(0.03, 0.03 + max(fw, 0.06), abs(i.uv.x)) : 0.0;
    return out_of(shade(i, rib * saturate(1.0 - fw)), i.motion);
}

// Wood: strips that face the camera, joined at the nodes, shaded round.
[shader("vertex")]
VOut wood_vs(uint vid : SV_VulkanVertexID,
             [[vk::location(0)]] float4 pos, [[vk::location(1)]] float4 up_r,
             [[vk::location(2)]] float4 tint, [[vk::location(3)]] float4 rot, [[vk::location(4)]] uint4 id)
{
    VOut o;
    uint corner = vid % 4u;
    Arch a = archs[id.y];
    Seg s = segs[vid / 4u];
    float e = float(vid / 4u - a.range.z);
    Place q = place_of(pos, up_r, rot);
    bool caster = F.sky_w.w > 0.5;
    uint kind = s.info & 15u;
    float sky = float((s.info >> 8u) & 255u) / 255.0;
    float3 h = rnd3(s.info >> 16u, id.x);
    float present = kind == 3u ? F.season[6].x : (kind == 4u ? F.season[5].x : 1.0);
    // half a stalk's blooms are not left hanging: the stalk and its heads share the season
    if (e >= rot.w || h.x >= present)
        return dropped();
    bool end = corner >= 2u;
    float sd = (corner == 1u || corner == 2u) ? 1.0 : -1.0;
    float3 lp = end ? s.b : s.a;
    float3 lean, lean0, still = pos.xyz + to_world(q, lp * q.scale * (F.sky_w.w == 1.0 ? CASTER_SQUASH : float3(1.0, 1.0, 1.0)));
    lean_of(pos.xyz, lp.z * q.scale.z, lean, lean0);
    float3 w = still + lean;
    o.motion = object_motion(F.view_proj, w, still + lean0);
    float3 tg = normalize(to_world(q, snorm(end ? s.tb : s.ta) * q.scale));
    float3 toeye = caster ? F.sun.xyz : -normalize(w);
    float3 across = cross(tg, toeye);
    across *= 1.0 / max(length(across), 0.05);
    float px = F.sky_w.w == 2.0 ? FINE_TEXEL_M : (caster ? 0.0 : length(w) * F.sun.w);
    float r = (end ? s.rb : s.ra) * lerp(1.0, q.scale.x, 0.7);
    float wide = max(r, 0.30 * px);
    w += across * (sd * wide);
    float3 sun = to_plant(q, F.sun.xyz);
    float thick = tint.w / (float(a.range.y) * q.scale.x * q.scale.y * q.scale.z);
    float3 mid = 0.5 * (s.a + s.b);
    float clear = caster ? 1.0 : exp(-path_depth(id.y, lp, sun, q.scale, thick));
    o.light = float4(clear, sky, saturate(mid.z / a.size.y), 16.0 + float(kind));
    // sagebrush and bitterbrush wood: shredding grey-brown bark (twigs measured
    // 0.157 0.127 0.100, optics lane); dead wood weathers to silver grey
    uint sp = uint(a.size.w + 0.5);
    float3 bark = sp == 4u ? float3(0.170, 0.155, 0.135) : (sp == 2u ? float3(0.125, 0.105, 0.085) : float3(0.185, 0.150, 0.115));
    float3 twig = sp == 3u ? float3(0.150, 0.095, 0.062) : (sp == 4u ? float3(0.135, 0.095, 0.075) : (sp == 2u ? float3(0.130, 0.098, 0.070) : float3(0.235, 0.200, 0.150)));
    float3 col = kind == 0u ? bark : (kind == 1u ? twig : (kind == 2u ? float3(0.230, 0.210, 0.185) : (kind == 3u ? float3(0.270, 0.190, 0.110) : (kind == 4u ? float3(0.260, 0.265, 0.140) : float3(0.270, 0.290, 0.195)))));
    if (kind == 5u) // rabbitbrush stems: grey bark below, white-felted green above
        col = lerp(float3(0.200, 0.175, 0.145), col, smoothstep(0.10, 0.40, o.light.z));
    o.refl = col * (0.75 + 0.5 * h.y) * lerp(float3(1.0, 1.0, 1.0), tint.rgb, 0.5);
    o.trans = float3(0.0, 0.0, 0.0);
    o.uv = float2(sd, s.along + (end ? length(s.b - s.a) : 0.0));
    o.more = float4(1.0, h.z, r, kind <= 2u ? 1.0 : 0.0);
    o.pos = mul(F.view_proj, float4(w, 1.0));
    o.wp = w;
    o.across = across;
    o.n = normalize(cross(across, tg));
    if (dot(o.n, toeye) < 0.0)
        o.n = -o.n;
    return o;
}

float vnoise(float2 p, uint seed)
{
    float2 i = floor(p), f = p - i;
    f = f * f * (3.0 - 2.0 * f);
    int2 k = int2(i);
    float a = rnd3(uint(k.x) * 7919u + seed, uint(k.y)).x, b = rnd3(uint(k.x + 1) * 7919u + seed, uint(k.y)).x;
    float c = rnd3(uint(k.x) * 7919u + seed, uint(k.y + 1)).x, d = rnd3(uint(k.x + 1) * 7919u + seed, uint(k.y + 1)).x;
    return lerp(lerp(a, b, f.x), lerp(c, d, f.x), f.y);
}

[shader("fragment")]
[earlydepthstencil]
Out wood_fs(VOut i)
{
    float x = clamp(i.uv.x, -0.98, 0.98);
    float3 n0 = normalize(i.n), ac = normalize(i.across);
    float r = i.more.z;
    float3 refl = i.refl;
    float relief = 1.0, tilt = 0.0;
    // bark in long fibres: around the stem in millimetres, along it in centimetres
    float around = asin(x) * r;
    float foot = max(fwidth(around), 1e-6);
    float keep = i.more.w * (1.0 - smoothstep(0.0012, 0.0045, foot)) * smoothstep(0.0025, 0.006, r);
    if (keep > 0.01)
    {
        uint seed = uint(i.more.y * 65535.0);
        float2 q = float2(around * 420.0, i.uv.y * 26.0);
        q.x += 1.3 * vnoise(float2(i.uv.y * 38.0, 3.0), seed);
        float f1 = vnoise(q, seed), f2 = vnoise(q * float2(2.9, 2.3) + 7.0, seed + 5u);
        float f1x = vnoise(q + float2(0.35, 0.0), seed);
        float groove = smoothstep(0.42, 0.12, f1);
        relief = 1.0 - keep * 0.78 * groove;
        refl *= lerp(1.0, (0.62 + 0.75 * f1) * (0.80 + 0.42 * f2), keep);
        refl = lerp(refl, refl * float3(1.10, 0.96, 0.82), keep * groove);
        tilt = keep * (f1 - f1x) * 2.4;
    }
    float3 n = normalize(n0 * sqrt(1.0 - x * x) + ac * (x + tilt));
    float share;
    float3 c = light_leaf(i, n, refl, float3(0.0, 0.0, 0.0), relief, 1.0, share);
    return out_of(float4(c, 1.0 + share), i.motion);
}
