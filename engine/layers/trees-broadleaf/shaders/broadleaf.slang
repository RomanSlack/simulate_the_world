// trees_broadleaf.draw (layers/trees-broadleaf/src/pass.rs): instanced archetype meshes,
// bark (opaque) and leaf cards (procedural leaves, alpha tested), into vis.depth and
// trees_broadleaf.surface: rgb = shade in terrain's shade units (albedo x (S direct + K
// sky)), a = 1 + the direct share of the shade (the resolve applies light.sun_vis to it).
// No `continue` or `break` in loops (they hung the L40S, docs/STATUS.md).

#include "../../plant-motion/shaders/sway.slang"
#include "aspen.slang"

struct Frame
{
    float4x4 view_proj; // camera-relative ECEF -> clip (rotation + reversed-Z projection)
    float4 enu_e;       // xyz anchor ENU axes in ECEF
    float4 enu_n;
    float4 enu_u;
    float4 sun;         // xyz: sun direction (ENU); w: radians per pixel
    float4 sun_w;       // rgb: terrain's direct weight S
    float4 sky_w;       // rgb: terrain's sky weight K, w: snow-covered ground fraction
    float4 misc;        // x: 1 = measured camera, -1 = measured caster; y: needle-spray terms off (pass.rs STW_SPRAY_OFF); z: spray cost experiments (STW_SPRAY_COST); w: 1 = broadleaf species are bare
    float4 plant_snow;  // load, east/north wind in m/s, thaw
    float4 wind_field[WIND_ROWS]; // layers/wind
};

struct Arch
{
    float4 crown_c; // xyz: crown ellipsoid centre (archetype m); w: extinction per m
    float4 crown_r; // xyz: radii; w: species index
};

struct Spec
{
    float4 refl;  // rgb leaf reflectance; w: leaf shape
    float4 trans; // rgb leaf transmittance; w: leaf length over card edge
    float4 bark;  // rgb bark albedo; w: furrow depth
};

[[vk::binding(0, 0)]] ConstantBuffer<Frame> fr;
[[vk::binding(1, 0)]] StructuredBuffer<Arch> archs;
[[vk::binding(2, 0)]] StructuredBuffer<Spec> specs;

struct VIn
{
    [[vk::location(0)]] float3 pos;
    [[vk::location(1)]] float3 nrm;
    [[vk::location(2)]] float2 uv;
    [[vk::location(3)]] uint meta;
    [[vk::location(4)]] float4 ipos; // xyz: base relative to the camera (ENU m); w: scale
    [[vk::location(5)]] float2 irot; // cos, sin of the yaw
    [[vk::location(6)]] uint iseed;
    [[vk::location(7)]] uint iarch;
};

struct VOut
{
    float4 pos : SV_Position;
    float3 lp : LP;   // archetype-local position
    float3 n : NRM;   // ENU normal
    float2 uv : UV;
    float3 wp : WP;   // camera-relative ENU position
    nointerpolation uint meta : META;
    nointerpolation uint seed : SEED;
    nointerpolation uint arch : ARCH;
    nointerpolation float scale : TREE_SCALE;
    nointerpolation float3 rot : ROT; // yaw and inverse horizontal stretch
    float2 motion : MOTION;            // NDC, this frame to the last (vis.motion)
    float girth : GIRTH; // radius of the wood (m)
};

float3 yaw(float3 v, float2 r)
{
    return float3(v.x * r.x - v.y * r.y, v.x * r.y + v.y * r.x, v.z);
}

// Local crown exposure, independent of the camera. Wind strips the
// upwind face first. A warm, sunlit sector loses its load earlier.
float retention(float3 radial)
{
    float speed = length(fr.plant_snow.yz);
    float windward = saturate(.5 - .5 * dot(radial.xy, fr.plant_snow.yz) / max(speed, .01));
    float wind = smoothstep(1.0, 10.0, speed) * (.23 + .74 * windward);
    float melt = fr.plant_snow.w * (.43 + .57 * saturate(dot(radial, fr.sun.xyz)));
    return fr.plant_snow.x * (1.0 - wind) * (1.0 - melt);
}

[shader("vertex")]
VOut tree_vs(VIn i)
{
    VOut o;
    float2 rot = i.iarch == 0xffffffffu ? float2(1.0, 0.0) : i.irot;
    float3 local = i.pos;
    float spread = length(rot);
    // A thinned aspen stem (pass.rs) is wider as a whole, as leaves.slang draws its leaves.
    bool thinned = spread > 1.001 && i.iarch != 0xffffffffu && uint(archs[i.iarch].crown_r.w) == SP_ASPEN;
    if (thinned)
    {
        rot /= spread;
        local.xy *= spread;
    }
    if (spread > 1.001 && !thinned)
    {
        // Grow the outer branches while keeping the bole at its original diameter.
        rot /= spread;
        local.xy *= lerp(1.0, spread, smoothstep(0.15, 0.53, length(local.xy)) * smoothstep(.5,1.5,local.z));
    }
    // Each crown favours one open side. Vary the pitch of its limbs and
    // the lean of the bole together across mesh levels and shadow casters.
    if (spread > 1.001 && !thinned)
    {
        float2 bias = float2(i.iseed & 255u, (i.iseed >> 8) & 255u) / 255.0 - .5;
        float pitch = float((i.iseed >> 16) & 255u) / 255.0;
        float r = length(local.xy);
        float branch = smoothstep(.22, .7, r) * smoothstep(.35, 1.4, local.z);
        local.xy *= 1.0 + .39 * branch * dot(bias, local.xy) / max(.01, r);
        local.z += branch * r * (.44 * pitch - .32);
        local.xy += .086 * bias * local.z;
    }
    if (fr.plant_snow.x > 0.0 && i.iarch != 0xffffffffu)
    {
        // Both needles and wood bend with distance from the stem. Keep
        // their joints together and apply the same bend to shadow casters.
        float r = length(local.xy);
        float3 radial = yaw(local, rot) / max(r, .01);
        float overhang = max(r - .23, 0.0);
        local.z -= .12 * overhang * smoothstep(.4, 1.8, local.z) * retention(float3(radial.xy, 0.0));
    }
    float3 w = yaw(local * i.ipos.w, rot) + i.ipos.xyz;
    if (fr.plant_snow.x > 0.0 && fr.misc.w > 0.5 && i.iarch != 0xffffffffu)
    {
        // Snow stands on a bare limb as a ridge about as high as the limb is thick, 8 cm at most
        // (estimate), and slides off steep wood. bark_fs colours it.
        float3 rn = yaw(i.nrm, rot);
        w.z += min(1.8 * float(i.meta) * 0.001 * i.ipos.w, 0.08) * smoothstep(0.35, 0.8, rn.z) * retention(rn);
    }
    // One motion for wood, sprays and shadow casters (layers/plant-motion). Canopy tiles store
    // measured height above ground in uv.x and are already ECEF; they move with a mean stem so
    // that shared tile edges stay closed.
    bool patchVertex = i.iarch == 0xffffffffu;
    float3 root, off;
    float tall = 18.0;
    float4 rnd = float4(0.5, 0.5, 0.0, 0.0);
    bool conifer = true;
    if (patchVertex)
    {
        float height = max(0., i.uv.x);
        root = w - height * fr.enu_u.xyz;
        off = float3(0.0, 0.0, height);
    }
    else
    {
        root = i.ipos.x * fr.enu_e.xyz + i.ipos.y * fr.enu_n.xyz + i.ipos.z * fr.enu_u.xyz;
        off = w - i.ipos.xyz;
        Arch a = archs[i.iarch];
        tall = max((a.crown_c.z + a.crown_r.z) * i.ipos.w, 0.5);
        conifer = uint(specs[uint(a.crown_r.w)].refl.w) == 4u;
        rnd = float4(h01(i.iseed), h01(i.iseed + 1u), h01(i.iseed + 2u), h01(i.iseed + 3u));
    }
    float4 air = wind_pair(fr.wind_field, root, conifer ? 0.9 : 1.2);
    float3 sway = tree_sway_in(fr.wind_field, 0u, air.xy, off, tall, rnd, conifer);
    float3 swayed = tree_sway_in(fr.wind_field, 1u, air.zw, off, tall, rnd, conifer);
    float3 e, was;
    if (patchVertex)
    {
        e = w + sway.x * fr.enu_e.xyz + sway.y * fr.enu_n.xyz + sway.z * fr.enu_u.xyz;
        was = w + swayed.x * fr.enu_e.xyz + swayed.y * fr.enu_n.xyz + swayed.z * fr.enu_u.xyz;
        w = e;
    }
    else
    {
        float3 b = w + swayed;
        w += sway;
        e = w.x * fr.enu_e.xyz + w.y * fr.enu_n.xyz + w.z * fr.enu_u.xyz;
        was = b.x * fr.enu_e.xyz + b.y * fr.enu_n.xyz + b.z * fr.enu_u.xyz;
    }
    o.pos = mul(fr.view_proj, float4(e, 1.0));
    o.motion = object_motion(fr.view_proj, e, was);
    o.lp = i.pos;
    o.scale = i.ipos.w;
    o.girth = float(i.meta) * 0.001 * i.ipos.w;
    o.n = yaw(i.nrm, rot);
    if (spread > 1.001)
        o.n = normalize(float3(o.n.xy / spread, o.n.z));
    o.uv = i.uv;
    if (i.iarch == 0xffffffffu)
    {
        float4 horizon = float4(i.meta & 255u, (i.meta >> 8) & 255u, (i.meta >> 16) & 255u, i.meta >> 24) * (1.5707963 / 255.0);
        float2 angle = float2(fr.sun.x >= 0 ? horizon.x : horizon.z, fr.sun.y >= 0 ? horizon.y : horizon.w);
        float elevation = atan2(fr.sun.z, length(fr.sun.xy));
        float obstruction = dot(angle, fr.sun.xy * fr.sun.xy) / max(dot(fr.sun.xy, fr.sun.xy), 1e-5);
        o.uv.y = smoothstep(-0.12, 0.12, elevation - obstruction);
    }
    o.wp = w;
    o.meta = i.meta;
    o.seed = i.iarch == 0xffffffffu ? uint(i.uv.y) : i.iseed;
    o.arch = i.iarch;
    // Canopy patches do not rotate. Their instance passes the local
    // vertical instead, so branch gaps do not move when the ENU anchor shifts.
    o.rot = i.iarch == 0xffffffffu ? float3(i.irot, asfloat(i.iseed))
                                   : float3(rot, 1.0 / max(1.0, spread));
    return o;
}

uint hash(uint x)
{
    x ^= x >> 16;
    x *= 0x7feb352du;
    x ^= x >> 15;
    x *= 0x846ca68bu;
    x ^= x >> 16;
    return x;
}

float h01(uint x)
{
    return float(hash(x) >> 8) * (1.0 / 16777216.0);
}

// Light reflected by the sunlit ground below, onto a surface with normal n (shade units).
// PLACEHOLDER ground albedo 0.25 (dry valley soil and grass) until terrain or materials
// publish the albedo at the tree's base.
float3 ground_bounce(float3 n)
{
    float3 rho = lerp(float3(.25), float3(.81,.84,.86), fr.sky_w.w);
    return rho * (fr.sun_w.rgb * max(fr.sun.z, 0.0) + fr.sky_w.rgb) * (0.5 - 0.5 * n.z);
}

// Length of the ray p + t d (t >= 0) inside the crown ellipsoid (archetype units).
float crown_path(Arch a, float3 p, float3 d)
{
    float3 q = (p - a.crown_c.xyz) / a.crown_r.xyz;
    float3 e = d / a.crown_r.xyz;
    float A = dot(e, e);
    float B = 2.0 * dot(q, e);
    float C = dot(q, q) - 1.0;
    float disc = B * B - 4.0 * A * C;
    if (disc <= 0.0)
        return 0.0;
    float s = sqrt(disc);
    float t1 = (-B - s) / (2.0 * A);
    float t2 = (-B + s) / (2.0 * A);
    return max(max(t2, 0.0) - max(t1, 0.0), 0.0);
}

// Half width of a leaf blade (in leaf lengths) at x in [0, 1] from base to tip.
float blade(uint shape, float x)
{
    float s = sin(3.14159265 * saturate(x));
    if (shape == 0u) // deltoid
        return 0.48 * pow(saturate(1.0 - x), 0.85) * sqrt(saturate(x * 5.0));
    if (shape == 1u) // lance
        return 0.13 * pow(s, 0.7);
    if (shape == 2u) // ovate leaflet
        return 0.26 * pow(s, 0.6) * (1.1 - 0.3 * x);
    if (shape == 4u) // needle spray (conifers, ADR 0026): outline of a flat shoot, widest
        return 0.30 * pow(s, 0.5) * (1.0 - 0.45 * x); // near its base, tapering to the bud
    // lobed (oak): rounded lobes along the margin
    return 0.32 * pow(s, 0.6) * (0.62 + 0.38 * cos(x * 5.0 * 6.2831853));
}

// Leaf coverage of a card at uv: leaves on a jittered grid, each a blade around a
// random axis. Returns (alpha, leaf id, along the blade, across the blade).
float4 leaf_mask(float2 uv, uint card, uint shape, float len, float fw)
{
    // Grid so that one leaf per cell covers about half the card.
    float lg = shape == 1u ? 1.9 : (shape == 4u ? 1.1 : 1.35);
    float g = clamp(round(lg / len), 2.0, 24.0);
    float2 cell = floor(uv * g);
    float best = 0.0;
    float id = 0.0;
    float bx = 0.0;
    float by = 0.0;
    for (int dy = -1; dy <= 1; dy++)
    {
        for (int dx = -1; dx <= 1; dx++)
        {
            float2 c = cell + float2(float(dx), float(dy));
            // Leaves only inside a round window: no square card silhouettes.
            if (all(c >= 0.0) && all(c < g) && length((c + 0.5) / g - 0.5) < 0.42)
            {
                uint hc = hash(card ^ hash(uint(c.x) + 97u * uint(c.y) + 7u));
                float2 ctr = (c + 0.5 + (float2(h01(hc), h01(hc + 1u)) - 0.5) * 0.6) / g;
                float ang = (h01(hc + 2u) - 0.5) * 2.4;
                float2 ax = float2(sin(ang), cos(ang));
                float L = len * (0.8 + 0.4 * h01(hc + 3u));
                float2 q = uv - ctr;
                float x = dot(q, ax) / L + 0.5;
                float y = (q.x * ax.y - q.y * ax.x) / L;
                float w = blade(shape, x);
                float inside = (x >= 0.0 && x <= 1.0) ? 1.0 : 0.0;
                // signed distance across the blade, in uv units
                float sd = (abs(y) - w) * L;
                if (shape == 4u)
                {
                    // Needles stand out of the outer 45% of the outline as a comb, 22 per
                    // side. Once they are under about a pixel the comb becomes the solid
                    // outline at 0.72 w, the same area (0.55 solid + 0.45 x 0.36 duty; ADR 0010).
                    float ph = x * 22.0 + 0.5 * h01(hc + 4u) + (y > 0.0 ? 0.5 : 0.0);
                    float comb = abs(frac(ph) - 0.5) * L / 22.0; // uv distance to a needle
                    float res = saturate(1.6 - fw * 22.0 / L);
                    float needle = abs(y) > 0.55 * w ? max(sd, comb - 0.18 * L / 22.0) : sd;
                    sd = lerp((abs(y) - 0.72 * w) * L, needle, res);
                }
                float a = inside * saturate(0.5 - sd / max(fw, 1e-4));
                if (a > best)
                {
                    best = a;
                    id = float(hc & 0xffffu);
                    bx = x;
                    by = y / max(w, 1e-3);
                }
            }
        }
    }
    return float4(best, id, bx, by);
}

// Needle spray (shape 4, conifers, ADR 0026): a flat branchlet along the card's v (from the
// shoot at v 0.15 to the bud at 0.95), side twigs alternating at about 50 degrees, shorter
// toward the tip, each twig carrying needles `wn` (needle length over the card edge) to
// each side, shorter toward its tip (only the axis and three nearby twigs are tested per
// point). Resolved needles are a comb (needles a quarter of their
// length apart, duty 0.5) outside a solid core of half their length; under about a pixel
// the comb becomes the solid band at 0.75 of the needle length, the same area (ADR 0010).
// CPU twin (coverage): `spray_coverage` in layers/trees-conifer/stand/src/near.rs.
static const int SPRAY_SIDE = 16;
static const float SPRAY_FIT_A = 0.00740;
static const float SPRAY_FIT_B = 6.081;
static const float SPRAY_FIT_C = -25.26;

float4 spray_mask(float2 uv, uint card, float wn, float fw, out float support)
{
    support = 0.0;
    float bend = (h01(card) - 0.5) * 0.12;
    float best = 0.0;
    float id = 0.0;
    float bx = 0.0;
    float by = 0.0;
    float sp = 0.25 * wn;
    float res = saturate(1.6 - fw / sp);
    // Only the axis and three twigs can reach a point: twigs of the point's side (even k
    // right, odd left) near the one whose 50 deg line through the point meets the axis.
    float ax = 0.5 + bend * saturate((uv.y - 0.15) / 0.736);
    int par = uv.x >= ax ? 0 : 1;
    float y0 = uv.y - abs(uv.x - ax) * 0.8391; // tan(40 deg): back along a 50 deg twig
    float tk = (y0 - 0.15) / 0.736 * float(SPRAY_SIDE) - 0.5;
    int k0 = int(round((tk - float(par)) * 0.5)) * 2 + par;
    for (int j = 0; j < 4; j++)
    {
        int k = j == 0 ? -1 : k0 + 2 * (j - 2);
        float2 a = float2(0.5, 0.15);
        float2 b = float2(0.5 + bend, 0.95);
        if (k >= SPRAY_SIDE || (j > 0 && k < 0))
        {
            a = float2(-9.0, -9.0); // no such twig
            b = float2(-9.0, -8.0);
        }
        else if (k >= 0)
        {
            float t = (float(k) + 0.5) / float(SPRAY_SIDE);
            a = float2(0.5 + bend * t, 0.15 + t * 0.8 * 0.92);
            float side = (k & 1) == 0 ? 1.0 : -1.0;
            float L = (0.36 * pow(1.0 - t, 0.6) + 0.05) * (0.8 + 0.4 * h01(card + 11u + uint(k)));
            float ang = radians(50.0 + (h01(card + 31u + uint(k)) - 0.5) * 20.0);
            b = a + float2(side * sin(ang), cos(ang)) * L;
        }
        float2 d = b - a;
        float2 p = uv - a;
        float t = saturate(dot(p, d) / dot(d, d));
        float dist = length(p - t * d);
        float w = wn * (0.55 + 0.45 * (1.0 - t));
        // Snow bridges neighbouring twigs but tapers towards the bud.
        if (fr.plant_snow.x > 0.0)
        {
            float width = w * (1.3 + 1.2 * h01(card + uint(k) + 97u));
            support = max(support, saturate(1.0 - dist / max(width,.001)));
        }
        float comb = abs(frac(t * length(d) / sp + 0.5 * h01(card + uint(k) + 51u)) - 0.5) * sp;
        float needle = dist > 0.5 * w ? max(dist - w, comb - 0.25 * sp) : dist - w;
        float sd = lerp(dist - 0.75 * w, needle, res);
        float al = saturate(0.5 - sd / max(fw, 1e-4));
        if (al > best)
        {
            best = al;
            id = float(k + 1);
            bx = t;
            by = dist / max(w, 1e-4);
        }
    }
    return float4(best, id, bx, by);
}

// Hashed alpha threshold (Wyman and McGuire 2017, "Hashed Alpha Testing", with their
// interpolation between grid scales and the CDF correction so thresholds stay uniform).
float hash3f(float3 p, uint seed)
{
    int3 q = int3(floor(p));
    uint h = hash(uint(q.x) * 73856093u ^ hash(uint(q.y) * 19349663u ^ hash(uint(q.z) * 83492791u ^ seed)));
    return float(h >> 8) * (1.0 / 16777216.0);
}

float hashed_threshold(float3 lp, uint seed)
{
    float md = max(length(ddx(lp)), length(ddy(lp)));
    float ps = 1.0 / max(md, 1e-6);
    float lp2 = log2(ps);
    float2 sc = float2(exp2(floor(lp2)), exp2(ceil(lp2)));
    float2 h2 = float2(hash3f(sc.x * lp, seed), hash3f(sc.y * lp, seed));
    float lf = frac(lp2);
    float x = (1.0 - lf) * h2.x + lf * h2.y;
    float a = min(lf, 1.0 - lf);
    float3 cases = float3(x * x / (2.0 * a * (1.0 - a)), (x - 0.5 * a) / (1.0 - a), 1.0 - (1.0 - x) * (1.0 - x) / (2.0 * a * (1.0 - a)));
    float t = x < 1.0 - a ? (x < a ? cases.x : cases.y) : cases.z;
    return clamp(t, 1e-6, 1.0);
}

// Mean coverage of the spray card for needle length wn (fit to the CPU twin
// `spray_coverage`, within 0.01 over wn 0.03 to 0.1).
float spray_cover(float wn)
{
    return SPRAY_FIT_A + SPRAY_FIT_B * wn + SPRAY_FIT_C * wn * wn;
}

struct FsOut
{
    float4 shade : SV_Target0;
    float2 motion : SV_Target1;
};

FsOut pack(float3 direct, float3 sky, float2 motion)
{
    FsOut o;
    float3 t = direct + sky;
    float ld = dot(direct, float3(0.25, 0.6, 0.15));
    float lt = max(dot(t, float3(0.25, 0.6, 0.15)), 1e-8);
    o.shade = float4(t, 1.0 + saturate(ld / lt));
    o.motion = motion;
    return o;
}

// A small standing-dead cohort loses all sprays, including in the sun
// atlas. Coarse lobes over these stems leave a gap for neighbouring crowns.
bool snag(uint seed)
{
    return fr.misc.x != 0.0 && (hash(seed & 0xffffffu) & 31u) == 0u;
}

// The same stem's wax and pigment drive both the envelope and its shoots.
float3 needle_tint(uint seed, float old)
{
    uint id = seed & 0xffffffu;
    float wax = h01(id ^ 0x10f7ce3u);
    float loss = smoothstep(.69, .99, h01(id ^ 0x5fc92au)) * old;
    float3 tint = lerp(float3(1.16,1.08,.74), float3(.85,.96,1.47), wax);
    return lerp(tint, float3(1.74,.81,.64), loss);
}

// Outer envelope only. Crevices receive less skylight and the existing
// depth and visibility passes see the actual projected canopy silhouette.
FsOut canopy_fs(VOut i)
{
    float d = length(i.wp);
    float fp = max(d * fr.sun.w, 0.01);
    float3 local = i.lp;
    uint3 q = uint3(int3(floor(local * 2.0)));
    float fleck = h01(q.x * 73856093u ^ q.y * 19349663u ^ q.z * 83492791u);
    float coverage = smoothstep(1.35, 3.2, i.uv.x) * smoothstep(190.0, 360.0, d);
    coverage *= 1.0 - smoothstep(2350.0, 3200.0, d);
    // Look through gaps between drooping boughs on the exposed faces.
    // Keep the field in patch coordinates and filter below the pixel.
    float rim = saturate(dot(i.n.xy, i.n.xy) + 0.24);
    float crown = 1.0 - smoothstep(0.5, 1.4, fp);
    float3 layer = local * 0.94 + dot(local, i.rot) * 2.3 * i.rot;
    uint3 branch = uint3(int3(floor(layer)));
    float twig = h01(branch.x * 73856093u ^ branch.y * 19349663u ^ branch.z * 83492791u);
    coverage *= 1.0 - crown * rim * (0.10 + 0.32 * twig);
    if (fleck >= coverage) discard;
    float detail = (twig - 0.5) * (1.0 - smoothstep(0.2, 1.0, fp));
    float openness = saturate(i.n.z);
    // Stagger the clusters vertically. Carry leaf-level roughness only
    // while it is resolved, with density and sky access varying more slowly.
    float tufts = 0.0;
    float2 tilt = 0.0;
    if (fp < 2.4)
    {
        float3 cell = local * float3(.65, .65, .46);
        float3 f = frac(cell);
        f = f*f*(3.0-2.0*f);
        [unroll] for (uint k = 0; k < 8; k++)
        {
            int3 bit = int3(k & 1, (k >> 1) & 1, k >> 2);
            uint3 t = uint3(int3(floor(cell)) + bit);
            uint key = t.x * 73856093u ^ t.y * 19349663u ^ t.z * 83492791u;
            float3 w = lerp(1.0-f, f, float3(bit));
            float weight = w.x*w.y*w.z * (1.0-smoothstep(.55, 2.4, fp));
            tufts += weight * (h01(key) - .5);
            tilt += weight * (float2(h01(key+1), h01(key+2)) - .5);
        }
    }
    float roughness = 0.65 + 0.18 * detail;
    float3 n = normalize(float3(i.n.xy * 0.69 + float2(detail,-detail) * roughness * 1.8 + tilt*2.4, 1.0));
    float light = saturate(dot(n, fr.sun.xyz));
    float3 rho = lerp(float3(0.056,0.073,0.032), float3(0.031,0.046,0.018),
                      smoothstep(3.0, 13.0, i.uv.x));
    rho *= needle_tint(i.seed, 1.0 - openness);
    rho *= (0.61 + 0.44 * openness + 0.54 * detail + 0.67 * tufts);
    // The lower tiers are nested under other sprays. Attenuate both
    // the direct path and the visible sky using measured sky access.
    float access = saturate(openness + 0.38 * tufts + 0.18 * detail);
    if (fr.plant_snow.x > 0.0)
    {
        float mass = retention(n) * (.12 + .78 * access + .22 * detail);
        rho = lerp(rho, float3(.83,.88,.94) * (.8 + .2 * n.z + .1 * tufts), saturate(mass));
    }
    float sun_path = exp(-1.58 * (1.0 - access) / max(fr.sun.z, .25));
    return pack(rho * fr.sun_w.rgb * light * i.uv.y * sun_path,
                rho * fr.sky_w.rgb * (0.16 + 0.84 * access), i.motion);
}

[shader("fragment")]
FsOut leaf_fs(VOut i, bool front : SV_IsFrontFace)
{
    if (snag(i.seed)) discard;
    if (i.arch == 0xffffffffu) return canopy_fs(i);
    Arch a = archs[i.arch];
    Spec s = specs[uint(a.crown_r.w)];
    uint shape = uint(s.refl.w);
    float fw = max(length(fwidth(i.uv)), 1e-5);
    bool spray = shape == 4u;
    uint cost = uint(fr.misc.z);
    if (spray && (cost & 4u) != 0u)
        discard;
    // Prefilter (ADR 0010): once a leaf (a spray's twig spacing for conifers) is under
    // about a pixel the card's coverage becomes a soft round clump of the same mean,
    // instead of aliasing leaf by leaf.
    float fade = smoothstep(0.35, 1.2, fw / (spray ? 0.1 : s.trans.w));
    bool needles = spray;
    float fan = needles ? 1.0 - smoothstep(0.02, 0.085, fw) : 0.0;
    // Fully prefiltered sprays skip the mask (their alpha is the mean coverage below).
    float4 m = float4(0.0, 0.0, 0.0, 0.0);
    float support = 0.0;
    if (!spray)
        m = leaf_mask(i.uv, i.meta, shape, s.trans.w, fw);
    else if (fade < 0.999 && (cost & 2u) == 0u)
        m = spray_mask(i.uv, i.meta, s.trans.w, fw, support);
    // Radius 0.314: area 0.31, the mask's measured mean coverage (grow.rs CARD_COVERAGE);
    // sprays from their own coverage, centred on the spray (v 0.55).
    float br = spray ? sqrt(spray_cover(s.trans.w) / 3.14159265) : 0.314;
    float blob = saturate(0.5 - (length(i.uv - (spray ? float2(0.5, 0.55) : float2(0.5, 0.5))) - br) / max(fw, 0.02));
    float alpha = lerp(m.x, blob, fade);
    float cap = 0.0;
    float relief = 0.0;
    float bias = h01(i.meta ^ i.seed);
    if (fr.plant_snow.x > 0.0)
    {
        float3 radial = normalize((i.lp - a.crown_c.xyz) / a.crown_r.xyz);
        float load = retention(yaw(radial, i.rot.xy));
        // Accretion joins the fan's gaps. Upright branchlets hold less
        // snow. Upper and outer layers screen the interior of the tree.
        float catchment = (.42 + .58 * abs(i.n.z)) * (.35 + .65 * smoothstep(-.9, .6, radial.z));
        float mass = load * catchment;
        float patch = smoothstep(0.0, .14, mass) * smoothstep(.05, .55, mass + .32 * (bias - .5));
        float bridge = spray ? support : m.x;
        float cluster = i.uv.y - .8 * abs(i.uv.x - .5);
        float ripples = sin(32.0 * cluster + 11.0 * bias) * (1.0 - smoothstep(.015,.07,fw));
        float margin = bridge + .1 * ripples - .62 + .48 * mass;
        float local_cap = patch * smoothstep(-.095-fw, .095+fw, margin);
        cap = lerp(local_cap, saturate(mass * .74), fade);
        relief = (bridge + .3 * ripples) * (1.0 - fade);
    }
    if (spray)
    {
        // Needle sprays: the mask fades to the card's mean coverage (rule 4 at every distance)
        // and is tested against a hashed threshold (Wyman and McGuire 2017): a hash of the
        // archetype-local position on a pixel-sized grid (planet-fixed, so stable), blended
        // between the two power-of-two grids around the pixel scale; TAA's sub-pixel jitter
        // moves the samples across the grid, so the dither integrates into partial coverage.
        alpha = lerp(m.x, spray_cover(s.trans.w), (cost & 2u) != 0u ? 1.0 : fade);
        // Several overlapping sprays share each patch of an unresolved crown.
        if (fr.misc.x > 0.5)
            alpha *= lerp(2.0 - alpha, 1.0, fan);
        alpha = max(alpha, cap);
        if (alpha < ((cost & 1u) != 0u ? 0.5 : hashed_threshold(i.lp, i.seed)))
            discard;
    }
    else if (alpha < 0.5)
        discard;

    uint leaf = hash(uint(m.y) ^ i.meta);
    float3 nc = normalize(front ? i.n : -i.n);       // card side facing the viewer
    float3 jit = float3(h01(leaf), h01(leaf + 5u), h01(leaf + 9u)) - 0.5;
    // Average porous shoot transmission when the individual clusters disappear.
    float visibility = needles ? 0.44 : 1.0;
    if (fan > 0.0)
    {
        // A resolved lateral carries several overlapping needle clusters.
        // Treat it as a porous cylinder with a woody core, never a flat blade.
        uint tuft = hash(uint(m.z * 9.0) + 31u * i.meta + uint(m.y));
        float3 lean = float3(h01(tuft), h01(tuft + 3u), h01(tuft + 6u)) - 0.5;
        jit = lerp(jit, 2.2 * lean, fan);
        float path = sqrt(saturate(1.0 - m.w * m.w));
        visibility = lerp(visibility, exp(-path * (0.36 + 1.65 * h01(tuft + 9u))), fan);
    }
    float3 nl = normalize(nc + jit * 0.9 * (1.0 - fade));
    // Crown normal (ellipsoid gradient), so the crown shades as a volume.
    float3 g = (i.lp - a.crown_c.xyz) / (a.crown_r.xyz * a.crown_r.xyz);
    float3 ncr = yaw(normalize(g * float3(i.rot.zz, 1.0)), i.rot.xy);
    float3 n = normalize(lerp(nl, ncr, 0.5));
    // Sun and up in archetype space for the crown path.
    float2 inv = float2(i.rot.x, -i.rot.y);
    // Transform a unit light ray into the unstretched crown. Keep its
    // length so crown_path returns distance in the stretched volume.
    float3 sl = yaw(fr.sun.xyz, inv) * float3(i.rot.zz, 1.0);
    float k = a.crown_c.w;
    float tmean = exp(-k * crown_path(a, i.lp, sl));
    // Sunflecks: the crown is clumped, so a shoot (card) is either in a gap of the
    // canopy above it (full sun) or behind leaves (umbra), with probability tmean of
    // being lit. Same mean as the smooth Beer-Lambert value, which takes over once a
    // card is under a few pixels (prefilter, ADR 0010).
    float lit = h01(hash(i.meta * 747796405u + i.seed)) < tmean ? 1.0 : 0.04;
    float tsun = lerp(lit, tmean, fade);
    float tup = exp(-k * 0.7 * crown_path(a, i.lp, float3(0.0, 0.0, 1.0)));
    float ao = 0.45 + 0.55 * tup;

    // A vertical ray alone misses the open sky beside a low whorl.
    // Sample the outward sky too, in the stretched crown's coordinates.
    if (needles)
    {
        float2 side = g.xy / max(length(g.xy), 1e-5);
        float3 oblique = float3(side * (.8 * i.rot.z), .6);
        float sideSky = exp(-k * .7 * crown_path(a, i.lp, oblique));
        float openSky = lerp(tup, sideSky, .48 * saturate(.8 - .4 * ncr.z));
        ao = .23 + .77 * openSky;
    }

    // Colour: per tree, per card and per leaf variation; a lighter midrib.
    float vt = 0.85 + 0.3 * h01(i.seed);
    float vl = 0.8 + 0.4 * h01(leaf + 13u);
    float yel = (h01(leaf + 21u) - 0.5) * 0.25;
    float3 refl = s.refl.rgb * vt * vl * float3(1.0 + yel, 1.0 + 0.3 * yel, 1.0 - yel);
    float rib = spray ? 0.0 : (1.0 - fade) * (1.0 - smoothstep(0.03, 0.09, abs(m.w))) * step(0.08, m.z);
    refl *= 1.0 + 0.25 * rib;
    float3 trans = s.trans.rgb * vt * vl;
    // The far scaffold drops fine branches. Approximate their projected share
    // in unresolved broadleaf cards, strongest inside the shaded crown.
    if (!spray)
    {
        float wood = fade * (0.22 + 0.24 * (1.0 - tup));
        refl = lerp(refl, s.bark.rgb * vt * 0.50, wood);
        trans *= 1.0 - wood;
    }
    if (needles && fr.misc.x > .5)
    {
        // Cool glaucous wax through warm, depleted lower needle cohorts.
        float old = saturate(.5 - .5 * (i.lp.z - a.crown_c.z) / a.crown_r.z);
        float3 tint = needle_tint(i.seed, old);
        refl *= tint;
        trans *= tint;
    }
    float3 l = fr.sun.xyz;
    float3 v = -normalize(i.wp);
    // Cuticle specular (GGX, alpha 0.25, F0 0.04): the sheen of sunlit leaves. In
    // shade units (albedo x S x n.l is radiance / pi), so the BRDF is scaled by pi.
    float nl_s = max(dot(nl, l), 0.0);
    float nv = max(dot(nl, v), 1e-3);
    float3 hv = normalize(l + v);
    float nh = max(dot(nl, hv), 0.0);
    // Needle sprays: needles are cylinders, so their facet normals spread round each needle
    // axis (a rough lobe, alpha 0.6 here), and a glint leaves the shoot only past the other
    // needles (1 - p, p the shoot's recollision probability 0.47, near.rs SHOOT_RECOLLISION).
    float alpha_s = spray ? 0.6 : 0.25;
    float a2 = alpha_s * alpha_s;
    float dd = nh * nh * (a2 - 1.0) + 1.0;
    float D = a2 / (3.14159265 * dd * dd);
    float F = 0.04 + 0.96 * pow(1.0 - max(dot(hv, v), 0.0), 5.0);
    float kg = 0.5 * alpha_s; // Smith-Schlick k = alpha / 2
    float G = (nl_s / (nl_s * (1.0 - kg) + kg)) * (nv / (nv * (1.0 - kg) + kg));
    float spec = 3.14159265 * D * F * G / (4.0 * nv + 1e-4) * (1.0 - 0.6 * fade) * (spray ? 1.0 - 0.47 : 1.0);
    float fsky = 0.05 + 0.95 * pow(1.0 - nv, 5.0);
    // The smooth grazing term belongs to planar leaves. An unresolved
    // cylinder sees the cosine-weighted hemisphere (Schlick average
    // F0 + (1-F0)/21), reduced by shoot recollision and sky view.
    if (needles)
        fsky = (0.04 + 0.96 / 21.0) * (1.0 - 0.47) * (0.73 + 0.27 * n.z);
    float t_spec = 1.0, t_sheen = 1.0, t_tr = 1.0, t_ref = 1.0, t_sky = 1.0;
    if (spray)
    {
        uint off = uint(fr.misc.y);
        t_spec = (off & 1u) != 0u ? 0.0 : 1.0;
        t_sheen = (off & 2u) != 0u ? 0.0 : 1.0;
        t_tr = (off & 4u) != 0u ? 0.0 : 1.0;
        tsun = (off & 8u) != 0u ? tmean : tsun;
        t_ref = (off & 16u) != 0u ? 0.0 : 1.0;
        t_sky = (off & 32u) != 0u ? 0.0 : 1.0;
    }
    float3 direct = fr.sun_w.rgb * tsun * (t_ref * refl * max(dot(n, l), 0.0) + t_tr * trans * max(-dot(lerp(nc, nl, fan), l), 0.0) + t_spec * spec);
    direct *= visibility;
    // The dry, fully sunlit ground estimate overlights downward-facing
    // shoots in a forest. Attenuate the indirect path under the crown.
    float3 bounce = ground_bounce(n) * (needles ? (0.08 + 0.32 * tmean) : 1.0);
    float3 sky = (fr.sky_w.rgb * (t_sky * (refl + 0.5 * trans) * (0.6 + 0.4 * n.z) + t_sheen * 0.6 * fsky) + t_sky * bounce * (refl + 0.5 * trans)) * ao;
    if (cap > 0.0)
    {
        // Vary each snow ridge's normal in the actual twig frame.
        float3 axis = abs(i.n.z) > .95 ? float3(0,1,0) : float3(0,0,1);
        float3 u = normalize(cross(i.n, axis));
        float3 tilt = u * (relief - .5) + cross(i.n,u) * ((bias - .5) * .6);
        float3 ns = normalize(float3(ncr.xy * .48, 1.0) + tilt * (1.0 - fade) + .18 * jit);
        float3 frost = lerp(float3(.83,.91,.98), float3(.63,.72,.78), fr.plant_snow.w) * (.92 + .08 * vl);
        float3 snow_sun = fr.sun_w.rgb * frost * saturate(dot(ns, l)) * lerp(tsun, tmean, .65);
        float3 snow_sky = fr.sky_w.rgb * frost * (.6 + .4 * ns.z) * (.18 + .82 * ao);
        direct = lerp(direct, snow_sun, cap);
        sky = lerp(sky, snow_sky, cap);
    }
    return pack(direct, sky, i.motion);
}

// A continuous field in each tree's own coordinates. No cylinder seam
// or change in the number of grooves as the branch tapers.
float wood_noise(float3 p, uint seed)
{
    int3 cell = int3(floor(p));
    float3 t = frac(p);
    t = t * t * (3.0 - 2.0 * t);
    float v = 0.0;
    [unroll] for (int k = 0; k < 8; ++k)
    {
        int3 bit = int3(k & 1, (k >> 1) & 1, k >> 2);
        uint3 c = uint3(cell + bit);
        float3 w = lerp(1.0-t, t, float3(bit));
        v += w.x*w.y*w.z * h01(seed ^ (c.x * 73856093u) ^ (c.y * 19349663u) ^ (c.z * 83492791u));
    }
    return 2.0 * v - 1.0;
}

// Two nearest sites define the bevel and the split between flakes.
// Wrap cell addresses around the tube, never across its length.
float2 bark_flake(float2 uv, int count, uint seed, float fp)
{
    int2 base = int2(floor(uv));
    float2 f = frac(uv);
    float first = 8.0, second = 8.0, tint = 0.0;
    [unroll] for (int y = -1; y <= 1; ++y)
    [unroll] for (int x = -1; x <= 1; ++x)
    {
        int2 c = base + int2(x,y);
        uint id = hash(uint((c.x + count) % count) * 73856093u ^ uint(c.y) * 19349663u ^ seed);
        float2 d = float2(x,y) + .12 + .76 * (float2(id & 1023u, (id >> 10) & 1023u) / 1024.0) - f;
        float r = dot(d,d);
        second = min(second, max(r,first));
        if (r < first)
            tint = float(id >> 20) / 2048.0 - 1.0;
        first = min(r,first);
    }
    float edge = sqrt(second) - sqrt(first);
    float width = .105 + fp;
    float gap = 1.0 - smoothstep(.0, width, edge);
    return float2((gap - min(.65,width)) * (.105/width), tint * smoothstep(0.0, width, edge));
}

// Extinction per metre of crown between the bark and its light: none where the leaves are gone.
// `shape` 4 is a needle spray, which stays on the tree all year.
float bark_extinction(bool dead, uint shape, float leaf_off, float k)
{
    return dead || (leaf_off > 0.0 && shape != 4u) ? 0.0 : k;
}

#include "bark.slang"

[shader("fragment")]
FsOut bark_fs(VOut i)
{
    Arch a = archs[i.arch];
    Spec s = specs[uint(a.crown_r.w)];
    float3 n = normalize(i.n);
    float3 dx = ddx(i.wp), dy = ddy(i.wp);
    float fp = max(length(dx), length(dy));
    float3 p = i.lp * i.scale;
    float weather = 0.0, grain = 0.0;
    float2 plate = 0.0, chip = 0.0;
    float2 warp = 0.0;
    bool furrowed = uint(s.refl.w) != 4u && s.bark.w >= 0.0;
    if (fp < .55)
        weather = wood_noise(p * float3(4.8,4.8,2.5), i.seed) * (1.0 - smoothstep(.16,.55,fp));
    float2 uv = float2(i.uv.x, i.uv.y * i.scale);
    float2 uvx = ddx(uv), uvy = ddy(uv);
    float2 filter = abs(uvx) + abs(uvy);
    // Old cottonwood and willow bark splits into long interlacing ridges.
    int around = uint(s.refl.w) == 4u ? 24 : 38;
    float2 plates = float2(float(around), uint(s.refl.w) == 4u ? 4.7 : 1.9);
    float span = max(filter.x * plates.x, filter.y * plates.y);
    if (span < 1.2)
    {
        float fibre = wood_noise(p * float3(61,61,17), i.seed + 3u);
        float fleck = wood_noise(p * float3(182,182,60), i.seed + 17u);
        float2 q = uv * plates + float2(weather*.53 + .10*fibre, .13*fibre) + .046*fleck;
        warp = q - uv * plates;
        if (!furrowed)
            plate = bark_flake(q, around, i.seed, span) * (1.0 - smoothstep(.35,1.2,span));
        if (!furrowed && span < .38)
            chip =bark_flake(q*3.0 + .14*fibre, 3 * around, i.seed + 73u, span*3.0) * (1.0 - smoothstep(.11,.38,span));
        grain = fibre * (1.0 - smoothstep(.006,.021,fp)) + fleck * (1.0 - smoothstep(.002,.009,fp));
        if (fp < .004)
            grain += .75 * wood_noise(p * float3(670,670,230), i.seed + 29u) * (1.0 - smoothstep(.001,.004,fp));
    }
    float depth = .32 + .68*s.bark.w;
    float split = plate.x * (.8 + .38 * weather) + .76*chip.x;
    float relief = depth * (.0017 * plate.y - .004 * split + .00125 * grain);
    bool white = s.bark.w < 0.0;
    float4 aspen = float4(0.0, 0.0, 0.0, 0.0);
    float fine2 = 0.0;
    if (white)
    {
        float r = max(float(i.meta) * 0.001 * i.scale, 0.002);
        float n1 = wood_noise(p * float3(5.0, 5.0, 2.2), i.seed + 5u);
        float n2 = fp < 0.03 ? wood_noise(p * float3(55.0, 55.0, 30.0), i.seed + 9u) : 0.0;
        fine2 = n2;
        float furrow = fp < 0.03 && p.z < 3.0 ? wood_noise(p * float3(40.0, 40.0, 5.5) + 0.6 * n1, i.seed + 13u) : 0.0;
        aspen = aspen_bark(uv, r, p.z, fp, n1, n2, furrow, i.seed);
        relief = aspen.w;
        split = 0.0;
        grain = n2;
    }
    // Screen derivatives of physical height mapped back to a surface gradient.
    float3 a1 = cross(dy, n), axis_y = cross(n, dx);
    float det = dot(dx, a1);
    float3 slope = sign(det) * (ddx(relief) * a1 + ddy(relief) * axis_y) / max(abs(det), 1e-10);
    n = normalize(n - slope / max(1.0, length(slope)));
    float base_height = max(0.0, i.lp.z * i.scale);
    // Ridges and furrows of the broadleaves.
    float lit = 1.0, open = 1.0;
    float3 ridges = 1.0;
    if (furrowed)
    {
        // Thin limbs and the upper stem keep smoother, paler bark.
        float old = smoothstep(.05, .26, i.girth) * lerp(1.0, .55, smoothstep(2.5, 9.0, base_height + weather));
        float shown = 1.0 - smoothstep(.35, 1.2, span);
        float strength = saturate(.3 + .7 * s.bark.w) * lerp(.35, 1.0, old);
        ridges = .92;
        if (shown > 0.0)
        {
            float3 gx = (uvx.x * a1 + uvy.x * axis_y) * plates.x;
            float3 gy = (uvx.y * a1 + uvy.y * axis_y) * plates.y;
            float over = sign(det) / max(abs(det), 1e-10);
            float deep = s.bark.w * old * min(.085 * i.girth, .04) * (1.0 + .3 * exp(-1.2 * base_height));
            Furrows w = bark_furrows(uv * plates + warp, gx * over, gy * over, n, -normalize(i.wp), fr.sun.xyz,
                                     deep * shown, 1.0 - smoothstep(.006, .014, fp), filter * plates, around, i.seed);
            n = w.n;
            float top = smoothstep(.2, .8, w.r.h);
            // Weathered grey tops, some freshly flaked and tan, over red-brown furrows.
            float fresh = frac(w.r.id * 37.0);
            bool flaked = fresh > .97 - .10 * smoothstep(-.1, .7, weather);
            float3 crown = lerp(float3(1.34, 1.27, 1.20), float3(1.76, 1.64, 1.56), frac(w.r.id * 11.0));
            crown = flaked ? lerp(float3(1.95, 1.62, 1.44), float3(1.70, 1.18, .92), frac(w.r.id * 91.0)) : crown;
            float3 cut = lerp(float3(.58, .49, .44), crown, top) * (1.0 - .45 * w.r.crack);
            // A furrow a few pixels wide is seen together with its lit edges.
            ridges = lerp(float3(.92, .92, .92), cut, shown * strength * (1.0 - .45 * smoothstep(.004, .02, fp)));
            lit = lerp(1.0, w.lit, shown);
            open = lerp(1.0, w.open, shown * strength);
            split = shown * (1.0 - w.r.h);
        }
        // Bark is darkest and thickest at the foot.
        ridges *= lerp(float3(.66, .62, .58), float3(1.0, 1.0, 1.0), smoothstep(-.1, 1.7, base_height + .5 * weather));
    }
    float wood = .90 + .20 * h01(i.seed + 3u);
    float3 tone = 1.0 + weather * float3(.20,.36,.49) + plate.y * float3(.45,.35,.29);
    float3 alb = s.bark.rgb * wood * max(.09, tone + depth * (.48 * grain + .33 * chip.y - .88 * split));
    if (furrowed)
        alb = s.bark.rgb * wood * ridges * (1.0 + weather * float3(.16,.20,.24)) * (1.0 + .34 * grain);
    if (white)
    {
        alb = aspen.rgb * wood;
        alb *= 1.0 + 0.14 * grain;
        // Dead stems weather grey and lose their bark in plates; the wood below is silvery
        // and checked along the grain, with a dark lip where the bark ends.
        if (dead_stem(i.seed, i.scale))
        {
            float edge = wood_noise(p * float3(3.0, 3.0, 0.9), i.seed + 21u) + 0.35 * wood_noise(p * float3(17.0, 17.0, 6.0), i.seed + 23u) + 0.12 * fine2 - 0.12;
            float check = wood_noise(p * float3(70.0, 70.0, 2.5), i.seed + 25u) * (1.0 - smoothstep(0.004, 0.012, fp));
            float3 silver = float3(0.225, 0.215, 0.190) * (1.0 + 0.45 * check + 0.12 * grain) * (0.8 + 0.4 * h01(i.seed + 7u));
            float w = 0.03 + 2.0 * fp;
            alb = lerp(alb * float3(0.70, 0.70, 0.68), silver, smoothstep(-w, w, edge));
            alb *= 1.0 - 0.6 * saturate(0.02 / w) * (1.0 - smoothstep(0.0, 0.06 + w, abs(edge)));
        }
    }
    bool bare = snag(i.seed);
    if (bare)
    {
        float grey = dot(alb, float3(.34,.51,.15));
        alb = lerp(alb, grey * float3(2.2,2.1,1.91), saturate(.83 + .3 * weather));
    }
    if (fr.plant_snow.x > 0.0)
    {
        float mantle = retention(normalize(i.n)) * smoothstep(.2,.75,i.n.z + .16 * weather);
        // On bare limbs the load goes piece by piece, about 0.7 m long, not by fading.
        if (fr.misc.w > 0.5)
            mantle = smoothstep(.0,.35,i.n.z + .1 * weather) * smoothstep(0.0, 0.3, 1.3 * retention(normalize(i.n)) - .5 - .5 * wood_noise(p * 1.4, i.seed + 41u));
        // The snow's own albedo (snow-ice): the blue is in the light, not in the snow.
        alb = lerp(alb, (fr.misc.w > 0.5 ? float3(.93,.95,.96) : float3(.84,.89,.94)) * (.94 + .10 * grain), mantle);
    }
    float2 inv = float2(i.rot.x, -i.rot.y);
    // Transform a unit light ray into the unstretched crown. Keep its
    // length so crown_path returns distance in the stretched volume.
    float3 sl = yaw(fr.sun.xyz, inv) * float3(i.rot.zz, 1.0);
    float k = bark_extinction(bare, uint(s.refl.w), fr.misc.w, a.crown_c.w);
    float tmean = exp(-k * crown_path(a, i.lp, sl));
    // The shadow atlas resolves gaps. Keep only the continuous attenuation
    // within the crown instead of thresholding independent cubes on the trunk.
    // Sky reaches a stem mostly from the side, below the crown.
    float tup = exp(-k * 0.7 * crown_path(a, i.lp, float3(0.0, 0.0, 1.0)));
    // Rough dielectric lobe. Cracks receive less grazing sky and sun.
    float rough = clamp(.78 + .10 * grain + .12 * split, .58, .96);
    float nl = saturate(dot(n, fr.sun.xyz));
    float3 view = -normalize(i.wp);
    float3 halfv = normalize(view + fr.sun.xyz);
    float nh = saturate(dot(n, halfv));
    float nv = saturate(dot(n, view));
    float a2 = rough * rough * rough * rough;
    float den = 1.0 + (a2 - 1.0) * nh * nh;
    float kgeom = .5 * rough;
    float fresnel = .04 + .96 * pow(1.0 - saturate(dot(view, halfv)), 5.0);
    float spec = .25 * fresnel * a2 / (den*den * lerp(nv, 1.0, kgeom) * lerp(nl, 1.0, kgeom));
    float3 direct = fr.sun_w.rgb * ((1.0 - fresnel) * alb + spec * saturate(1.0 - split)) * nl * tmean;
    float3 sky = (fr.sky_w.rgb * (0.6 + 0.4 * n.z) * (0.55 + 0.45 * tup) + ground_bounce(n)) * alb;
    if (uint(s.refl.w) == 4u)
    {
        // Optical depth of neighbouring foliage rises below the canopy top.
        float depth = saturate((a.crown_c.z + a.crown_r.z - i.lp.z) / (2.0 * a.crown_r.z));
        direct *= exp(-1.12 * depth / max(fr.sun.z, .25));
        // A bole below the live crown sees little sunlit ground.
        sky = alb * (fr.sky_w.rgb * (0.6 + 0.4 * n.z) * (0.35 + 0.65 * tup)
                     + ground_bounce(n) * (0.08 + 0.32 * tmean)) * exp(-1.05 * depth);
    }
    // Bright surrounding gaps also feed diffuse light sideways under
    // crowns. Limit the direct contribution to partial gap exposure.
    float3 gap = fr.sky_w.rgb + .22 * fr.sun_w.rgb * saturate(fr.sun.z);
    sky += alb * gap * (.34 * fr.sky_w.w * saturate(1.0 - n.z));
    direct *= lit;
    sky *= open;
    // Ground occludes the lower hemisphere at the root collar.
    float collar = 1.0 - smoothstep(.0, .18 + i.meta * .0015 * i.scale, base_height);
    sky *= 1.0 - .22 * collar;
    // Bark at the soil line receives splash and holds moisture.
    float wet = collar * (.21 + .11 * weather + .08 * plate.y);
    // Soil and litter shield the lowest few centimetres. Break the
    // contact line along furrows so moisture follows the bark relief.
    float soil = 1.0 - smoothstep(.0, .12 + .035 * weather + .035 * split, base_height);
    wet += (.32 - .14 * wet) * soil;
    direct *= 1.0 - wet;
    sky *= 1.0 - wet;
    return pack(direct, sky, i.motion);
}
