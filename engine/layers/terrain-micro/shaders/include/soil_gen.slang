// Bare soil as a height field with colour, generated on integer lattices (ADR 0128).
//
// Position is an integer count of finest units (UNIT = 2^-11 m, 0.49 mm) in the region's
// tangent plane, so every cell address is exact. Every feature is a pure function of
// (cell, region seed, soil parameters). A feature smaller than a few texels gives way to its
// mean colour, so a coarser level shows the average of the finer one.
//
// What it draws, coarse to fine: tilt of the surface (4 m to 6 cm), gopher mounds, deer and
// coyote prints, shrinkage cracks and curled plates, sand ripples, stones (fist to 2 mm),
// clods and crumbs, biological crust, straw, salt bloom, grains.

static const float UNIT = 1.0 / 2048.0;

struct Soil            // one map node; src/soil.rs SoilParams has the same order
{
    float4 dry;        // rgb dry fine-earth colour, w moisture 0..1
    float4 tex;        // clay, sand (fractions), stone cover 0..1, stone roundness 0..1
    float4 crust;      // cracking 0..1, salt 0..1, biological crust 0..1, organic matter 0..1
    float4 lith;       // stone colour rgb, w litter 0..1
};

struct Ground
{
    float h;           // m, relative to the terrain surface (mean about 0)
    float3 rgb;        // reflectance, linear
    float litter;      // share that lies under plant litter, whose colour the grass owns
};

uint s_mix(uint x0)
{
    uint x = x0;
    x ^= x >> 16; x *= 0x7feb352du; x ^= x >> 15; x *= 0x846ca68bu; x ^= x >> 16;
    return x;
}
uint s_hash(int2 c, uint salt) { return s_mix(salt ^ s_mix(asuint(c.x) ^ s_mix(asuint(c.y) ^ 0x9E3779B9u))); }
#include "ground_history.slang"

float s_u(uint h) { return float(h >> 8) * (1.0 / 16777216.0); }
float s_b(uint h, uint k) { return float((h >> (8u * k)) & 255u) * (1.0 / 255.0); }

// lattice cell of 2^k units and the position in it [0, 1)
int2 s_cell(int2 p, uint k, out float2 f)
{
    f = (float2(p & int2((1 << int(k)) - 1)) + 0.5) / float(1u << k);
    return p >> int2(int(k));
}

// zero-mean gradient noise, about -0.7..0.7, cell 2^k units
float s_noise(int2 p, uint k, uint salt)
{
    float2 f;
    int2 c = s_cell(p, k, f);
    float2 w = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    float v[4];
    for (int i = 0; i < 4; i++)
    {
        int2 o = int2(i & 1, i >> 1);
        uint h = s_hash(c + o, salt);
        float2 g = float2(s_b(h, 0u), s_b(h, 1u)) * 2.0 - 1.0;
        v[i] = dot(g, f - float2(o));
    }
    return 1.4 * lerp(lerp(v[0], v[1], w.x), lerp(v[2], v[3], w.x), w.y);
}

// resolved share of a feature of size s (m) at texel t (m)
float s_keep(float s, float t) { return smoothstep(1.2, 2.6, s / t); }

// The highest grain of one size class above the bed. One to three grains per cell, each
// wholly inside its 2 x 2 neighbourhood. Shape: a dome cut by hashed planes; `round_` blends
// from broken (0) to water-worn (1). Height field, so undercuts are vertical walls.
struct SGrain { float h; uint id; float wall; float2 q; };

SGrain s_grains(int2 p0, uint k, uint salt, float cover, float hr, float round_, float bury, float bed)
{
    SGrain b;
    b.h = -1.0; b.id = 0u; b.wall = 1.0; b.q = float2(0.0);
    // each size class on a lattice turned its own way (3-4-5 triangles), or cells line up in rows
    int2 p = p0;
    if (k % 3u == 1u) p = (int2(4 * p0.x + 3 * p0.y, 4 * p0.y - 3 * p0.x) * 51) >> 8;
    if (k % 3u == 2u) p = (int2(3 * p0.x - 4 * p0.y, 3 * p0.y + 4 * p0.x) * 51) >> 8;
    float2 f;
    int2 c = s_cell(p, k, f);
    float d0 = float(1u << k) * UNIT;
    // mean outline area of a grain here is 0.30 of the cell: slots for the asked cover
    float want = -log(1.0 - min(cover, 0.9)) / 0.30;
    int slots = clamp(int(ceil(want)), 1, 3);
    float occ = min(want / float(slots), 1.0);
    int2 o0 = int2(f.x < 0.5 ? -1 : 0, f.y < 0.5 ? -1 : 0);
    for (int i = 0; i < 4 * slots; i++)
    {
        int2 o = o0 + int2(i & 1, (i >> 1) & 1);
        uint h = s_hash(c + o, salt + uint(i >> 2) * 0x51ED27u);
        if (s_u(h) < occ)
        {
            uint h1 = s_mix(h ^ 0x2C1B3C6Du);
            uint h2 = s_mix(h ^ 0x68E31DA4u);
            float size = lerp(0.55, 1.0, s_b(h1, 0u) * s_b(h1, 0u) * 0.5 + 0.5 * s_b(h1, 1u));
            float2 ctr = float2(o) + float2(float(h2 & 65535u), float(h2 >> 16)) * (1.0 / 65536.0);
            float2 r = (f - ctr) / (0.5 * size);
            float2 a = normalize(float2(s_b(h1, 2u) - 0.4987, s_b(h1, 3u) - 0.5));
            float e = lerp(0.55, 0.95, s_b(h, 0u));
            float2 v = float2(dot(r, a), dot(r, float2(-a.y, a.x)) / e);
            float rr = dot(v, v);
            if (rr < 1.0)
            {
                uint h3 = s_mix(h ^ 0x85EBCA6Bu);
                uint h4 = s_mix(h ^ 0x1B56C4E9u);
                float dome = sqrt(1.0 - rr);
                float top = 0.80 + 0.5 * dot(float2(s_b(h3, 0u), s_b(h3, 1u)) - 0.5, v);
                // five side faces, unevenly spaced, steep to sloping
                float cut = top;
                for (uint n = 0u; n < 5u; n++)
                {
                    float az = 1.2566 * (float(n) + 0.8 * s_b(s_mix(h3 + n), 0u));
                    float g = 0.9 + 1.5 * s_b(s_mix(h4 + n), 1u);
                    float face = 0.30 + g * (0.58 + 0.30 * s_b(s_mix(h4 + n), 2u) - dot(v, float2(cos(az), sin(az))));
                    // edges are worn: the two faces meet in a curve
                    float j = saturate(0.5 + (cut - face) / 0.36);
                    cut = lerp(cut, face, j) - 0.18 * j * (1.0 - j);
                }
                float sh = lerp(min(cut, dome * 1.15), dome * 0.92, round_);
                // chips and pits on what is big enough to show them
                if (k >= 5u) sh += 0.12 * s_noise(p + int2(h1 & 8191u), k - 2u, h2) + 0.03 * s_noise(p + int2(h1 & 8191u), k - 4u, h2);
                // the cover changes within a grain: near its limit the grain sinks, it is not cut
                sh -= 1.3 * (1.0 - saturate((occ - s_u(h)) * 7.0));
                float z = bed + d0 * size * hr * (sh - bury * (0.5 + s_b(h3, 2u)));
                if (z > b.h) { b.h = z; b.id = h | 1u; b.wall = saturate(sh * 1.6); b.q = v; }
            }
        }
    }
    return b;
}

// Shrinkage polygons of cell 2^k units: distance to the nearest border (cells), a hash per
// border pair (some never opened) and the plate's hash.
float s_plates(int2 p, uint k, uint salt, out float pair, out float plate)
{
    float2 f;
    int2 c = s_cell(p, k, f);
    float best = 9.0;
    float2 rb = float2(0.0);
    uint ib = 0u;
    for (int i = 0; i < 9; i++)
    {
        int2 o = int2(i % 3 - 1, i / 3 - 1);
        uint h = s_hash(c + o, salt);
        float2 r = float2(o) + 0.12 + 0.76 * float2(float(h & 65535u), float(h >> 16)) * (1.0 / 65536.0) - f;
        float d = dot(r, r);
        if (d < best) { best = d; rb = r; ib = h; }
    }
    float e = 9.0;
    pair = 0.0;
    for (int i = 0; i < 25; i++)
    {
        int2 o = int2(i % 5 - 2, i / 5 - 2);
        uint h = s_hash(c + o, salt);
        float2 r = float2(o) + 0.12 + 0.76 * float2(float(h & 65535u), float(h >> 16)) * (1.0 / 65536.0) - f;
        float2 q = r - rb;
        float l = dot(q, q);
        if (l > 1e-5)
        {
            float x = dot(0.5 * (r + rb), q / sqrt(l));
            if (x < e) { e = x; pair = s_u(s_mix(h ^ ib)); }
        }
    }
    plate = s_u(s_mix(ib));
    return e;
}

// Distance (m) to the zero line of a noise of cell 2^k units: winding lines that never end.
float s_line(int2 p, uint k, uint salt, out float2 across)
{
    int e = 1 << (int(k) - 5);
    float v = s_noise(p, k, salt);
    float2 gr = float2(s_noise(p + int2(e, 0), k, salt), s_noise(p + int2(0, e), k, salt)) - v;
    float l = max(length(gr), 1e-4);
    across = gr / l;
    return v / l * float(e) * UNIT;
}

// A hoof or paw print at local coordinates q (m, y forward): depth profile, 1 at the floor,
// slightly negative where the edge is pushed up.
float s_hoof(float2 q)   // mule deer: two pointed toes, 7.5 cm long
{
    float2 a = float2(abs(q.x) - 0.0125 - 0.05 * max(q.y, 0.0) * 0.1, q.y);
    float w = 0.0115 * sqrt(saturate(1.0 - pow(abs(a.y + 0.004) / 0.040, 2.0))) * (1.0 - 0.35 * saturate(a.y / 0.038));
    float d = length(float2(max(abs(a.x) - w, 0.0), max(abs(a.y) - 0.037, 0.0)));
    float in_ = 1.0 - smoothstep(0.0, 0.006, d);
    return in_ - 0.30 * exp(-pow((d - 0.012) / 0.007, 2.0)) * (1.0 - in_);
}
float s_paw(float2 q)    // coyote: one pad, four toes, 6.5 cm long
{
    float d = length((q - float2(0.0, -0.012)) * float2(1.0, 1.25)) - 0.014;
    d = min(d, length((float2(abs(q.x), q.y) - float2(0.009, 0.026)) * float2(1.35, 1.0)) - 0.0085);
    d = min(d, length((float2(abs(q.x), q.y) - float2(0.021, 0.011)) * float2(1.35, 1.0)) - 0.0080);
    float in_ = 1.0 - smoothstep(-0.001, 0.004, d);
    return in_ - 0.2 * exp(-pow((d - 0.008) / 0.005, 2.0)) * (1.0 - in_);
}

// Straw, leaf bits and twigs: thin raised rods, one per cell and layer.
// laid: 0, or 1 over the litter here (ADR 0182). Then the straw lies the way the history left it, and
// is there or not as a whole: both are read once, at the middle of its cell.
void s_straw(int2 p, uint k, uint salt, float share, float thick, float t, inout Ground g, float bed, float laid)
{
    float2 f;
    int2 c = s_cell(p + int2(int(salt * 977u & 1023u), int(salt * 577u & 1023u)), k, f);
    uint h = s_hash(c, salt);
    float own = share;
    float3 way = float3(0.0);          // xy: how it was laid, longer the surer; z: litter there
    if (laid > 0.0 && s_u(h) < 3.0 * share)
    {
        way = gh_laid(((c << int2(int(k))) + (1 << (int(k) - 1))) - int2(int(salt * 977u & 1023u), int(salt * 577u & 1023u)));
        own = share * way.z * laid;
    }
    if (s_u(h) < own)
    {
        uint g1 = s_mix(h ^ 0x165667B1u);
        float span = float(1u << k) * UNIT;
        float az = 3.1415927 * s_b(h, 0u);
        if (dot(way.xy, way.xy) > s_b(h, 3u) * s_b(h, 3u)) az = atan2(way.y, way.x) + 1.6 * (s_b(h, 0u) - 0.5);
        float2 a = float2(cos(az), sin(az));
        float len = 0.10 + 0.36 * s_b(h, 1u);
        float2 x = f - 0.5 - (0.48 - len) * (2.0 * float2(s_b(g1, 0u), s_b(g1, 1u)) - 1.0);
        float al = dot(x, a) / len;
        if (abs(al) < 1.0)
        {
            float bow = (s_b(g1, 2u) - 0.4) * (k > 6u ? 0.05 : 0.10);
            float y = (dot(x, float2(-a.y, a.x)) - bow * (1.0 - al * al)) * span;
            float w = thick * lerp(0.00025, 0.0009, s_b(g1, 3u) * s_b(g1, 3u) * s_b(g1, 3u)) * saturate(6.0 * (1.0 - abs(al)));
            float m = saturate((w - abs(y)) / t + 0.5) * min(1.0, 2.0 * w / t);
            float3 dry = lerp(float3(0.40, 0.310, 0.190), float3(0.230, 0.190, 0.140), s_b(s_mix(g1), 0u));
            if (thick > 1.5) dry = lerp(float3(0.125, 0.095, 0.070), float3(0.20, 0.175, 0.15), s_b(s_mix(g1), 0u));   // twig bark, weathering to grey
            dry *= 0.70 + 0.6 * s_b(s_mix(g1), 1u);
            // it lies on the bed, one end propped a little: a stone or clod that stands higher hides it
            float z = bed + 0.0006 + 0.0018 * s_b(s_mix(g1), 2u) * (0.5 + 0.5 * al) + 1.3 * w * sqrt(saturate(1.0 - (y * y) / max(w * w, 1e-9)));
            // a profile no sharper than the texels can carry, or its edge turns into stairs
            float r2 = saturate(1.0 - (y * y) / ((w + 1.1 * t) * (w + 1.1 * t)));
            if (z > g.h)
            {
                g.rgb = lerp(g.rgb, dry, m);
                g.h = lerp(g.h, z, r2 * r2 * (3.0 - 2.0 * r2) * min(1.0, 3.0 * w / t));
            }
        }
    }
}

// Small annuals and rosettes that came up where seed and water were caught: 3 to 8 leaves from
// one point, each a low arch. k: cell 2^k units, one plant at most.
void s_sprout(int2 p, uint k, uint salt, float share, float green, float t, inout Ground g, float bed)
{
    float2 f;
    int2 c = s_cell(p + int2(int(salt * 733u & 511u), int(salt * 389u & 511u)), k, f);
    uint h = s_hash(c, salt);
    float span = float(1u << k) * UNIT;
    float kp = s_keep(0.06 * span, t);
    uint g1 = s_mix(h ^ 0x27D4EB2Fu);
    float3 leaf = lerp(float3(0.260, 0.195, 0.105), lerp(float3(0.085, 0.115, 0.045), float3(0.130, 0.145, 0.085), s_b(g1, 0u)), s_b(g1, 1u) < green ? 1.0 : 0.0);
    if (kp < 1.0) g.rgb = lerp(g.rgb, lerp(float3(0.260, 0.195, 0.105), float3(0.108, 0.130, 0.065), green), 0.16 * share * (1.0 - kp));
    if (kp > 0.0 && s_u(h) < share)
    {
        float size = lerp(0.18, 0.46, s_b(h, 0u) * s_b(g1, 2u));
        float2 x = f - 0.5 - (0.49 - size) * (2.0 * float2(s_b(h, 1u), s_b(h, 2u)) - 1.0);
        float r = length(x) / size;
        if (r < 1.0)
        {
            float n = 3.0 + floor(5.99 * s_b(g1, 3u));
            float turn = atan2(x.y, x.x) / 6.2831853 + 0.5 + s_b(h, 3u);
            float i = floor(turn * n);
            uint li = s_mix(h ^ uint(int(i) % int(n) + 7));
            float len = 0.55 + 0.45 * s_b(li, 0u);
            float off = (turn * n - i - 0.5 + 0.3 * (s_b(li, 1u) - 0.5)) / n * 6.2831853 * r;   // across, in plant radii
            float u = r / len;
            float half_ = 0.17 * (0.35 + 0.65 * s_b(g1, 0u)) * sin(3.1415927 * saturate(0.10 + 0.90 * u));
            float cover = u < 1.0 ? saturate((half_ - abs(off)) * size * span / t + 0.5) * kp : 0.0;
            float across = saturate(abs(off) / max(half_, 1e-3));
            float z = bed + size * span * (0.10 + 0.55 * u * (1.25 - u) * (0.6 + 0.8 * s_b(li, 2u)) + 0.05 * across);
            if (cover > 0.0 && z > g.h)
            {
                float3 col = leaf * (0.72 + 0.5 * s_b(li, 3u)) * (0.80 + 0.35 * u) * (across < 0.18 ? 1.25 : 1.0);
                g.rgb = lerp(g.rgb, col, cover);
                g.h = lerp(g.h, z, cover);
            }
        }
    }
}

// Pebble cover over its mean, and litter cover; twins in src/history.rs, whose test holds their means
float h_stones(float s) { return 0.83 * min(s * s, 3.5); }
float h_litter(float mean, float l) { return min(0.72 * mean * min(l, 3.0), 1.0); }

// Share of the ground under cobbles, which the history must know before it starts.
float s_cobbles(int2 p, float stony, uint seed)
{
    return stony * saturate(0.5 + 1.3 * s_noise(p, 13u, seed ^ 0x11u) + 0.9 * s_noise(p, 11u, seed ^ 0x12u) + 0.5 * stony);
}

Ground soil_eval(int2 p, float t, Soil s, uint seed, History w)
{
    Ground g;
    float clay = s.tex.x, sand = s.tex.y, stony = s.tex.z, worn = s.tex.w;
    float crack = s.crust.x, salt = s.crust.y, bio = s.crust.z, om = s.crust.w;

    // patches: what varies over decimetres to metres
    float n4m = s_noise(p, 13u, seed ^ 0x11u);
    float n1m = s_noise(p, 11u, seed ^ 0x12u);
    float n50 = s_noise(p, 10u, seed ^ 0x13u);
    float n25 = s_noise(p, 9u, seed ^ 0x14u) * s_keep(0.25, t);
    float n12 = s_noise(p, 8u, seed ^ 0x15u) * s_keep(0.125, t);
    float n6 = s_noise(p, 7u, seed ^ 0x16u) * s_keep(0.0625, t);
    float n3 = s_noise(p, 6u, seed ^ 0x17u) * s_keep(0.03125, t);
    float n1 = s_noise(p, 5u, seed ^ 0x18u) * s_keep(0.0156, t);

    // sealed: crusted, flat and pale. loose: crumbly. They trade places in patches.
    float flat_ = max(crack, salt);
    float sealed = saturate(0.45 + 0.9 * n1m + 0.7 * n50 + 0.9 * flat_ - 0.5 * om);
    float loose = 1.0 - sealed;
    float rough = lerp(1.0, 0.30, flat_);

    float h = rough * (0.030 * n4m + 0.020 * n1m + 0.013 * n50 + 0.0085 * n25 + (0.40 + 0.60 * loose) * (0.0090 * n12 + 0.0065 * n6 + 0.0042 * n3 + 0.0022 * n1));
    float hollow = saturate(0.5 - 1.1 * n1m - 0.8 * n50 - 0.5 * n25);
    if (w.on)
    {
        // The history has the forms down to a decimetre; only the grain below it is added here.
        // Where nothing moved the skin sealed, where stems and straw broke the fall it stayed loose.
        hollow = saturate(0.9 * w.water - 0.4);
        sealed = saturate(0.15 + 0.75 * w.still + 0.35 * (1.0 - min(w.litter, 2.0)) + 0.9 * flat_ - 0.5 * om);
        loose = 1.0 - sealed;
        h = rough * (0.8 * w.h + (0.40 + 0.60 * loose) * (0.0065 * n6 + 0.0042 * n3 + 0.0022 * n1));
    }

    // ---- trail: feet and hooves keep a line bare, sunk and sealed. About one per 60 m
    float trail = 0.0;
    {
        float2 ac;
        float e = abs(s_line(p, 17u, seed ^ 0x6001u, ac)) + 0.09 * n1m + 0.10 * n50 + 0.13 * n25 + 0.09 * n12;
        float used = smoothstep(-0.10, 0.10, s_noise(p, 18u, seed ^ 0x6002u)) * (1.0 - flat_);
        trail = used * (1.0 - smoothstep(0.08, 0.32, e));
        h += used * (0.008 * exp(-pow((e - 0.36) / 0.10, 2.0)) - 0.024 * (1.0 - smoothstep(0.02, 0.36, e)));
        sealed = lerp(sealed, 1.0, 0.85 * trail);
        loose = 1.0 - sealed;
    }

    // ---- gopher mound: one per 8 m cell at most, a low fan of fresh crumbs
    float fresh = 0.0;
    float burrow = 0.0;
    {
        float2 f;
        int2 c = s_cell(p, 14u, f);
        uint m = s_hash(c, seed ^ 0x3001u);
        if (s_u(m) < 0.30 * (1.0 - flat_) * (1.0 - 0.8 * stony))
        {
            float2 r = (f - 0.25 - 0.5 * float2(s_b(m, 0u), s_b(m, 1u))) * 8.0;
            float rad = 0.16 + 0.12 * s_b(m, 2u);
            float d = length(r * float2(1.0, 0.85)) / rad + 0.35 * n25 + 0.22 * n12;
            fresh = 1.0 - smoothstep(0.75, 1.15, d);
            h += 0.050 * (1.0 - smoothstep(0.0, 1.25, d)) * (0.8 + 0.5 * n12);
            // one in three is a ground squirrel's: the hole stays open at the edge of its fan
            float hole = length((r - float2(0.0, 0.9 * rad)) * float2(1.0, 1.25)) - 0.036 - 0.006 * n6;
            if (s_b(s_mix(m), 0u) < 0.33) burrow = 1.0 - smoothstep(-0.010, 0.006, hole);
            h = lerp(h, -0.055, burrow);
        }
    }

    // ---- prints: a straight run of an animal per 4 m cell, spaced by its stride
    float trod = 0.0;
    {
        float2 f;
        int2 c = s_cell(p, 13u, f);
        uint m = s_hash(c, seed ^ 0x4001u);
        float soft = saturate(1.2 - 2.0 * stony) * (0.55 + 0.45 * s.dry.w + 0.4 * sand);
        if (s_u(m) < 0.40 && s_keep(0.02, t) > 0.0)
        {
            bool deer = s_b(m, 0u) < 0.7;
            float az = 6.2831853 * s_b(m, 1u);
            float2 a = float2(cos(az), sin(az));
            float2 x = (f - 0.5) * 4.0;
            float2 q = float2(dot(x, float2(-a.y, a.x)), dot(x, a));
            float stride = deer ? 0.52 : 0.38;
            float i = floor(q.y / stride + 0.5);
            uint hi = s_mix(m ^ uint(int(i) + 64));
            float side = (int(i) & 1) == 0 ? 1.0 : -1.0;
            q.x -= side * (deer ? 0.06 : 0.035) + 0.05 * sin(q.y * 1.3 + 6.28 * s_b(m, 2u));
            q.y -= i * stride + (s_b(hi, 0u) - 0.5) * 0.05;
            float yaw = (s_b(hi, 1u) - 0.5) * 0.35 + side * 0.08;
            q = float2(q.x * cos(yaw) - q.y * sin(yaw), q.x * sin(yaw) + q.y * cos(yaw));
            if (abs(i * stride) < 1.7 && dot(q, q) < 0.01)
            {
                float w = soft * (0.5 + 0.5 * s_b(hi, 2u)) * s_keep(0.02, t);
                trod = w * (deer ? s_hoof(q) : 0.6 * s_paw(q));
                h -= 0.012 * trod;
            }
        }
    }

    // ---- fine-earth colour
    // the survey's colours are of crushed, smoothed samples; a natural surface is darker
    float3 dry = 0.72 * s.dry.rgb;
    float3 rgb = dry * (1.0 + 0.16 * n1m + 0.12 * n25 + 0.10 * n6 + 0.08 * n3);
    rgb *= lerp(0.86, 1.08, sealed) * (1.0 + 0.10 * trail);                    // a sealed skin is paler than crumbs
    // grains of the fine earth itself, a millimetre or two
    float grit = s_noise(p, 3u, seed ^ 0x19u) * s_keep(0.0039, t);
    float grain = s_noise(p, 1u, seed ^ 0x1Au) * s_keep(0.001, t);
    rgb *= 1.0 + 0.16 * grit + 0.26 * grain;
    h += 0.0007 * grit + 0.0003 * grain;
    rgb = lerp(rgb, dry * float3(0.70, 0.67, 0.64), 0.8 * fresh);   // fresh earth is moist

    // ---- cracks
    float wall = 0.0;
    if (crack > 0.02 || clay > 0.2)
    {
        float strength = max(crack, 0.45 * smoothstep(0.18, 0.45, clay) * sealed);
        // ragged borders: the lattice point is moved by noise, in whole units
        int2 pw = p + int2(int(26.0 * n6 + 11.0 * n3 + 5.0 * n1), int(26.0 * s_noise(p, 7u, seed ^ 0x71u) + 11.0 * s_noise(p, 6u, seed ^ 0x72u) + 5.0 * s_noise(p, 5u, seed ^ 0x73u)));
        uint k = crack > 0.55 ? 8u : 7u;
        for (uint lv = 0u; lv < 2u; lv++)
        {
            uint kk = lv == 0u ? k : k - 2u;
            float cs = float(1u << kk) * UNIT;
            float pair, plate;
            float e = s_plates(pw, kk, seed ^ (0x5001u + lv), pair, plate) * cs;
            float open_ = lv == 0u ? strength * lerp(smoothstep(0.55, 1.0, pair + 0.3 * n12), 0.45 + 0.55 * pair, saturate(1.6 * strength - 0.5)) : strength * smoothstep(0.30, 0.75, pair) * smoothstep(0.02, 0.30, n50 + 0.6 * n25);   // fine nets, in patches
            float w = cs * (lv == 0u ? 0.050 : 0.035) * open_;
            float kp = s_keep(2.2 * w + 1e-6, t);
            float in_ = 1.0 - smoothstep(0.35 * w, w + 0.0004, e);
            float depth = min(0.22 * cs, 6.0 * w) * open_;
            h -= kp * depth * in_;
            // plates dry from the top and curl: a raised rim and a dished middle
            h += kp * open_ * cs * 0.030 * (exp(-e / (0.09 * cs)) - 0.35) * (1.0 - in_);
            wall = max(wall, kp * in_);
            rgb *= 1.0 + 0.16 * open_ * (plate - 0.5);
            // a crack thinner than a texel is a dark line of its share, then the plate's mean tone
            float line_ = saturate((w - e) / t + 0.5) * min(1.0, 2.0 * w / t);
            rgb *= 1.0 - 0.75 * (1.0 - kp) * lerp(4.0 * w / cs, line_, s_keep(0.5 * cs, t));
        }
    }

    // ---- sand ripples, crests bent by the metre patch
    float ripple = smoothstep(0.62, 0.90, sand) * (1.0 - stony) * s_keep(0.05, t);
    if (ripple > 0.0)
    {
        float2 f;
        s_cell(p, 13u, f);
        float ph = float(p.y & 0xFFFFF) * UNIT / 0.085 + 1.9 * n1m + 1.4 * n50 + 0.8 * n25;
        float x = frac(ph);
        h += ripple * 0.0045 * (x < 0.68 ? x / 0.68 : (1.0 - x) / 0.32);
    }

    // ---- tree and shrub roots laid bare where a trail has worn a humus soil down
    float root = 0.0;
    float rooty = trail * smoothstep(0.28, 0.50, om);
    if (rooty > 0.0)
    {
        for (uint i = 0u; i < 2u; i++)
        {
            float2 ac;
            float r0 = lerp(0.006, 0.016, s_b(s_hash(p >> int2(13), seed ^ (0x6101u + i)), 0u));
            float e = abs(s_line(p, 12u - i, seed ^ (0x6011u + i), ac)) / r0;
            float up = rooty * smoothstep(-0.05, 0.15, s_noise(p, 11u, seed ^ (0x6021u + i))) * s_keep(2.0 * r0, t);
            float z = up * r0 * 1.1 * sqrt(saturate(1.0 - e * e));
            if (z > 0.0002) { h += z; root = max(root, saturate(2.0 * z / r0)); }
        }
        float bark = 0.75 + 0.6 * s_noise(p, 4u, seed ^ 0x6031u) + 0.5 * n1;
        rgb = lerp(rgb, float3(0.150, 0.110, 0.078) * bark, 0.9 * root);
    }

    // ---- biological crust: dark, knobby, only where nothing scours it
    float bc = bio * smoothstep(-0.35, 0.50, 0.55 * n50 + 0.6 * n25 + 0.5 * n12 + 0.5 * n6 + 0.4 * n3 - 0.25 * n1m) * (1.0 - fresh) * (1.0 - trail);
    if (w.on) bc = bio * smoothstep(0.25, 0.85, w.still + 0.35 * n12 + 0.45 * n6 + 0.35 * n3 - 0.25 * (w.litter - 1.0)) * (1.0 - fresh) * (1.0 - trail);
    {
        float knob = s_noise(p, 5u, seed ^ 0x81u) * s_keep(0.0156, t);
        float fine = s_noise(p, 4u, seed ^ 0x82u) * s_keep(0.0078, t);
        h += bc * (0.0045 * max(knob, -0.2) + 0.0024 * fine + 0.002);
        float3 dark = lerp(float3(0.055, 0.046, 0.034), float3(0.030, 0.029, 0.026), saturate(0.5 + 1.4 * fine));
        float pale = smoothstep(0.30, 0.55, fine + 0.6 * s_noise(p, 3u, seed ^ 0x83u) * s_keep(0.0039, t));
        dark = lerp(dark, float3(0.24, 0.235, 0.19), 0.35 * pale);   // cyanolichen and Psora squamules
        rgb = lerp(rgb, dark, 0.72 * bc);
    }

    // ---- salt bloom on rims and rises
    float white = salt * smoothstep(-0.30, 0.60, 0.3 * n50 + 0.6 * n12 + 0.7 * n6 + 0.6 * n3 + 0.4 * salt - 0.35 * hollow) * (1.0 - wall);
    rgb = lerp(rgb, float3(0.56, 0.52, 0.45), 0.60 * white);
    h += 0.0012 * white * (1.0 + s_noise(p, 3u, seed ^ 0x91u) * s_keep(0.0039, t));

    h = clamp(h, -0.055, 0.045);                        // the march looks between -60 and +90 mm
    // ---- crumbled old litter: a grey-brown film between plants, thickest in hollows
    // (measured-optics.md: 9 parts decomposed grass litter, 1 part cured grass)
    float lit = s.lith.w * saturate(0.55 + 1.3 * n50 + 1.2 * n25 + 0.7 * n12 + 0.45 * hollow) * (1.0 - fresh) * (1.0 - 0.8 * trail);
    float heap = 0.0;
    if (w.on)
    {
        lit = h_litter(s.lith.w, w.litter) * (1.0 - fresh) * (1.0 - 0.8 * trail);
        heap = saturate(1.3 * lit - 0.45);
        h = min(h + 0.007 * lit * lit * (1.0 + 0.8 * n6 + 0.6 * n3), 0.055);   // it lies in heaps
    }
    float duff = lit * saturate(1.0 + 1.3 * n6 + 1.2 * n3 + 1.2 * n1 + 1.1 * grit + 0.8 * grain);
    rgb = lerp(rgb, float3(0.166, 0.123, 0.080) * (1.0 + 0.5 * grit + 0.5 * grain), 0.95 * duff);

    g.h = h;
    g.rgb = rgb;
    // Gravel sheds litter, sand buries it; what is left keeps the grass's thatch and straw.
    g.litter = saturate(1.6 * lit) * (1.0 - smoothstep(0.04, 0.30, stony)) * (1.0 - sand) * (1.0 - max(root, burrow));

    if (w.on) g.litter = 0.0;                           // the history lays its own

    // ---- stones, coarse to fine; those too small to resolve leave their mean colour
    float3 stone_mean = s.lith.rgb;
    // gravel gathers in patches and in the lag between clods
    float lag = max(stony, 0.05 * (1.0 - max(flat_, sand))) * saturate(0.50 + 1.3 * n4m + 0.9 * n1m + 0.6 * n50 + 0.6 * n25 + 0.5 * stony) * (1.0 - 0.9 * fresh) * (1.0 - 0.85 * white) * (1.0 - 0.55 * trail) * (1.0 - max(root, burrow));
    float cobble = lag;
    if (w.on)
    {
        float bare_ = (1.0 - 0.9 * fresh) * (1.0 - 0.85 * white) * (1.0 - 0.55 * trail) * (1.0 - max(root, burrow));
        cobble = s_cobbles(p, stony, seed);
        lag = max(stony, 0.05 * (1.0 - max(flat_, sand))) * saturate(0.50 + 0.45 * stony) * h_stones(w.stone) * (1.0 - 0.6 * heap) * bare_;
    }
    float cov[6] = { 0.06, 0.10, 0.20, 0.32, 0.36, 0.30 };   // 125, 62, 31, 16, 8, 4 mm at full stoniness
    float bed = h;
    bool stone = false;
    for (int i = 0; i < 6; i++)
    {
        uint k = uint(8 - i);
        float d = float(1u << k) * UNIT;
        float c = cov[i] * (i < 2 ? cobble : lag);
        float kp = s_keep(0.7 * d, t);
        if (c > 0.002)
        {
            if (kp < 1.0 && !stone) g.rgb = lerp(g.rgb, stone_mean, c * (1.0 - kp));
            if (kp > 0.0)
            {
                SGrain q = s_grains(p, k, seed ^ (0xA001u + uint(i) * 0x101u), c * kp, i == 0 ? 0.42 : 0.50, worn, 0.30, bed);
                if (q.id != 0u && q.h > g.h)
                {
                    uint r = s_mix(q.id ^ 0x77u);
                    float3 col = stone_mean * lerp(0.55, 1.45, s_b(r, 0u));
                    float warm = s_b(r, 1u) - 0.5;
                    col *= 1.0 + float3(0.30, 0.0, -0.26) * warm;
                    // speckle in the stone's own frame, dust in its foot
                    float sp = s_noise(p + int2(r & 4095u), 3u, r) * s_keep(0.0039, t) + s_noise(p + int2(r & 4095u), 1u, r) * s_keep(0.001, t);
                    col *= 1.0 + 0.30 * sp;
                    float foot = saturate((q.h - bed) / (0.30 * d));
                    col = lerp(rgb, col, lerp(0.35, 0.82, foot));
                    g.h = lerp(g.h, q.h, kp);
                    g.rgb = lerp(g.rgb, col, kp);
                    g.litter *= 1.0 - kp;
                    stone = true;
                }
            }
        }
    }

    // ---- clods and crumbs of the soil itself
    if (!stone && root < 0.3)
    {
        float crumbly = (1.0 - burrow) * saturate(loose * (0.55 + 0.9 * clay + 0.5 * om) + 0.9 * fresh) * (1.0 - 0.8 * flat_) * (1.0 - 0.6 * bc) * saturate(0.65 + 1.1 * n50 + 1.0 * n25 + 0.8 * n12 + fresh);
        float cc[6] = { 0.10, 0.20, 0.32, 0.42, 0.45, 0.40 };  // 31, 16, 8, 4, 2, 1 mm
        bed = g.h;
        for (int i = 0; i < 6; i++)
        {
            uint k = uint(6 - i);
            float d = float(1u << k) * UNIT;
            float kp = s_keep(0.8 * d, t);
            float c = cc[i] * (i < 3 ? crumbly : lerp(0.35, 1.0, crumbly)) * (1.0 - 0.5 * white);
            if (kp > 0.0 && c > 0.004)
            {
                SGrain q = s_grains(p, k, seed ^ (0xB001u + uint(i) * 0x101u), c * kp, 0.52, 0.55, 0.38, bed);
                if (q.id != 0u && q.h > g.h)
                {
                    float v = s_b(s_mix(q.id ^ 0x99u), 0u);
                    float3 col = rgb * (0.80 + 0.40 * v);
                    // quartz and dark mineral grains among the fines of sandy soils
                    if (i >= 3 && s_b(s_mix(q.id ^ 0x9Bu), 1u) < 0.35 * sand)
                        col = lerp(col, v > 0.8 ? float3(0.09, 0.08, 0.07) : float3(0.34, 0.285, 0.21) * (0.7 + 0.5 * v), 0.55);
                    g.h = lerp(g.h, q.h, kp);
                    g.rgb = lerp(g.rgb, col, kp);
                }
            }
        }
    }

    // ---- straw and leaf bits lodge in hollows
    if (lit > 0.01)
    {
        float kp = 1.0 - smoothstep(0.0030, 0.0080, t);
        float kp2 = 1.0 - smoothstep(0.004, 0.010, t);
        float mean_cover = 0.30 * lit;
        g.rgb = lerp(g.rgb, float3(0.215, 0.165, 0.105), mean_cover * (1.0 - kp));
        if (kp2 > 0.0)
        {
            float b2 = h;
            float laid = w.on ? 1.0 / max(w.litter, 0.15) : 0.0;
            // lengths from 1 to 11 cm
            s_straw(p, 5u, seed ^ 0xC001u, kp * 0.40 * lit, 0.7, t, g, b2, laid);
            for (uint i = 0u; i < 2u; i++) s_straw(p, 6u, seed ^ (0xC101u + i * 0x11u), kp * 0.60 * lit, 0.8, t, g, b2, laid);
            for (uint i = 0u; i < 4u; i++) s_straw(p, 7u, seed ^ (0xC201u + i * 0x11u), kp * 0.75 * lit, 1.0, t, g, b2, laid);
            for (uint i = 0u; i < 4u; i++) s_straw(p, 8u, seed ^ (0xC401u + i * 0x11u), kp * 0.60 * lit, 1.2, t, g, b2, laid);
            if (w.on)
            {
                // heaps are mats of many stems; long dead stems, seed husks
                for (uint i = 0u; i < 7u; i++) s_straw(p, 7u - (i & 1u), seed ^ (0xC501u + i * 0x11u), kp * heap, 0.9, t, g, b2 + 0.0004 * float(i), laid);
                for (uint i = 0u; i < 3u; i++) s_straw(p, 8u, seed ^ (0xC601u + i * 0x11u), kp * heap, 1.1, t, g, b2 + 0.001 * float(i), laid);
                for (uint i = 0u; i < 2u; i++) s_straw(p, 9u, seed ^ (0xC701u + i * 0x11u), kp2 * 0.5 * lit, 1.45, t, g, b2 + 0.002, laid);
                for (uint i = 0u; i < 2u; i++) s_straw(p, 4u, seed ^ (0xC801u + i * 0x11u), kp * 0.45 * lit * hollow, 1.45, t, g, b2, 0.0);
            }
            // twigs, where the soil is dark enough to have grown shrubs
            for (uint i = 0u; i < 2u; i++) s_straw(p, 8u, seed ^ (0xC301u + i * 0x11u), kp2 * 0.45 * lit * saturate(2.5 * om), 3.0, t, g, b2, laid);
        }
    }

    // ---- annuals: each kind in its own patches, where water and a little litter were caught
    if (w.on)
    {
        float catch_ = smoothstep(0.85, 1.5, w.water) * (1.0 - smoothstep(1.8, 2.8, w.litter)) * (1.0 - trail) * (1.0 - fresh) * (1.0 - salt) * saturate(om + 0.35) * (1.0 - w.stands);
        s_sprout(p, 7u, seed ^ 0xE001u, 0.75 * catch_ * smoothstep(0.0, 0.25, s_noise(p, 12u, seed ^ 0xE101u) + 0.5 * n25), 0.75, t, g, h);
        s_sprout(p, 6u, seed ^ 0xE002u, 0.80 * catch_ * smoothstep(0.0, 0.25, s_noise(p, 11u, seed ^ 0xE102u) + 0.5 * n25), 0.45, t, g, h);
        s_sprout(p, 8u, seed ^ 0xE003u, 0.50 * catch_ * smoothstep(0.05, 0.3, s_noise(p, 13u, seed ^ 0xE103u) + 0.4 * n50), 0.85, t, g, h);
    }

    // ---- moisture: hollows, cracks and prints stay dark (moist soil is 0.35 to 0.45 of dry,
    // measured-optics.md)
    g.rgb *= 1.0 - 0.65 * burrow;                       // the shaft below the relief's floor
    float wet = saturate(s.dry.w * (0.45 + lerp(0.8, 0.3, flat_) * hollow + 0.35 * n6) + 0.25 * s.dry.w * wall + 0.3 * s.dry.w * max(trod, 0.0));
    g.rgb *= lerp(float3(1.0), float3(0.42, 0.38, 0.35), wet);
    g.rgb = clamp(g.rgb, 0.008, 0.80);
    return g;
}
