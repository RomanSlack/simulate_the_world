// Shared by talus.slang and deposit.slang: the integer addresses, weathering and packing of loose
// rock. The hashes and the size law are those of talus.rs and deposit.rs, bit for bit.

static const float SMALLEST = 0.018; // talus.rs SMALLEST_M

uint hash(uint x)
{
    x ^= x >> 16u; x *= 0x7feb352du;
    x ^= x >> 15u; x *= 0x846ca68bu;
    return x ^ (x >> 16u);
}
uint pcg(uint x) { return hash(x + 0x9e3779b9u); }
float unit(uint h) { return float(hash(h)) / 4294967296.0; }
uint rotl(uint x, uint k) { return x << k | x >> (32u - k); }
uint key3(uint a, uint b, uint c) { return hash(hash(a) ^ rotl(hash(b), 13u) ^ rotl(hash(c), 7u) ^ 0x51a7e5e5u); }

float vnoise(uint face, uint2 k, uint shift, uint salt)
{
    uint2 c = k >> shift;
    float2 f = float2(k & ((1u << shift) - 1u)) / float(1u << shift);
    f = f * f * (3.0 - 2.0 * f);
    float v00 = unit(key3(c.x, c.y, salt ^ face)), v10 = unit(key3(c.x + 1u, c.y, salt ^ face));
    float v01 = unit(key3(c.x, c.y + 1u, salt ^ face)), v11 = unit(key3(c.x + 1u, c.y + 1u, salt ^ face));
    return lerp(lerp(v00, v10, f.x), lerp(v01, v11, f.x), f.y);
}
float patchy(uint face, uint2 k, float cover)
{
    float m = 0.12 + 0.62 * (0.6 * vnoise(face, k, 13u, 0x77u) + 0.4 * vnoise(face, k, 11u, 0x78u));
    return smoothstep(m - 0.16, m + 0.16, cover);
}
float occupancy(float k, float coarse)
{
    float x = 4.0 + 2.0 * coarse - k;
    return min(0.13 * pow(1.7, x), 0.92) * smoothstep(-0.9, 0.3, x);
}

// What a pile of stones too small to see takes from the sun by its own shadows and tilted faces.
// Fitted so that the mean light is the same as with the stones drawn, within 2 % from 2 cm to 12 m a
// pixel, sun 15 to 60 degrees up. rise: height of the sun per metre along the slope. Twin: deposit.rs.
float own_shade(float rise) { return 0.20 + 0.033 / max(rise, 0.12); }

// What a face has been through, 0 fresh break, then iron stain, varnish, lichen at 1
float weathered(float age, float h, float skyward)
{
    return saturate(age * (0.26 + 0.42 * h) + 0.24 * age * skyward + 0.05 * h);
}

// 3 bits weathering, 3 bits shadow, 2 bits lithology (2 quartzite to 5 granite)
float pack(float past, float dark, uint lith)
{
    uint a = uint(saturate(past) * 7.0 + 0.5) | uint(saturate(dark) * 7.0 + 0.5) << 3u | (clamp(lith, 2u, 5u) - 2u) << 6u;
    return float(a) / 255.0;
}

// Mean reflectance of the weathered faces (the means of geology's rockface.slang palettes)
float3 rock_mean(uint lith)
{
    if (lith == 5u) return float3(0.30, 0.28, 0.25);  // granite
    if (lith == 4u) return float3(0.15, 0.12, 0.10);  // argillite, shale
    if (lith == 3u) return float3(0.25, 0.23, 0.20);  // limestone
    return float3(0.28, 0.22, 0.18);                  // quartzite and the rest
}

struct LooseTop
{
    float h;        // height of the highest stone here above the ground (m)
    float shadow;   // height up to which stones towards the sun shade this place
    float2 tilt;    // slope of the face, in the horizontal frame
    uint seed;      // that stone's
    float up;       // 1 on a top face, less on a flank
    float w;        // how far the highest stone here is drawn, 0 where only unseen ones lie
};

// Adds the stones of class k around `key`. m: metres per finest unit along i, along the axis
// square to it, and the shear; fall, sun: unit vectors in that frame; rise: the sun's height per metre.
void loose_class(inout LooseTop t, uint k, uint face, int2 key, float2 sub, float3 m, float2 fall, float2 sun, float rise, float cover, float coarse, float w)
{
    uint sh = 4u + k;
    int2 cell = int2(uint2(key) >> sh); // unsigned: half of a face lies above 2^31
    float p = cover * occupancy(float(k), coarse);
    float step_ = float(1u << sh);
    [loop] for (int c = 0; c < 9; ++c)
    {
        int2 ci = cell + int2(c % 3 - 1, c / 3 - 1);
        uint seed = key3(uint(ci.x), uint(ci.y), k | face << 5u);
        if (unit(seed ^ 0x11u) < p)
        {
            float2 at = float2((ci << sh) - key) - sub + (0.08 + 0.84 * float2(unit(seed ^ 0x22u), unit(seed ^ 0x33u))) * step_;
            float2 r = float2(at.x * m.x + at.y * m.z, at.y * m.y); // from here to the stone (m)
            float b = 0.5 * SMALLEST * float(1u << k) * exp2(pow(unit(seed ^ 0x44u), 1.35));
            uint g = 0x9e3779b9u;
            float a = b / (0.50 + 0.42 * unit(seed + 3u * g));
            float hz = b * (0.36 + 0.60 * unit(seed + 4u * g) * sqrt(unit(seed + 2u * g))) * 1.5 * w;
            float turn = unit(seed + 6u * g) < 0.6 ? 0.9 * (unit(seed + 7u * g) - 0.5) + (unit(seed + 8u * g) < 0.5 ? 0.0 : 1.5708) : 6.2832 * unit(seed + 7u * g);
            float2 x0 = fall * cos(turn) + float2(-fall.y, fall.x) * sin(turn);
            float2 y0 = float2(-x0.y, x0.x);
            float2 q = -float2(dot(r, x0) / a, dot(r, y0) / b); // here, in the stone's half axes
            // outline: a box with two corners broken off
            float2 c1 = normalize(float2(1.0, 0.55 + unit(seed + 21u * g))), c2 = normalize(float2(-1.0, 0.4 + 1.2 * unit(seed + 22u * g)));
            float4 e = float4(abs(q.x) / 0.92, abs(q.y) / 0.90, abs(dot(q, c1)) / 0.92, abs(dot(q, c2)) / 0.90);
            float edge = max(max(e.x, e.y), max(e.z, e.w));
            float2 lean = 0.55 * (float2(unit(seed + 23u * g), unit(seed + 24u * g)) - 0.5);
            float h = hz * (1.0 + 0.6 * dot(lean, q));
            if (edge < 1.0 && h > t.h)
            {
                float2 out_ = edge == e.x ? x0 * sign(q.x) : edge == e.y ? y0 * sign(q.y) : edge == e.z ? (x0 * c1.x + y0 * c1.y) * sign(dot(q, c1)) : (x0 * c2.x + y0 * c2.y) * sign(dot(q, c2));
                float flank = smoothstep(0.70, 0.80, edge);
                t.h = h;
                t.w = w;
                t.seed = seed;
                t.tilt = w * lerp(-lean.x * x0 - lean.y * y0, 1.15 * out_, flank);
                t.up = 1.0 - 0.7 * flank;
            }
            // the ray to the sun passes the stone at t* with miss distance d
            float ts = dot(r, sun);
            float2 miss = r - ts * sun;
            float rad = lerp(a, b, 0.6);
            float chord2 = 1.0 - dot(miss, miss) / (rad * rad);
            if (chord2 > 0.0 && ts > 0.0)
                t.shadow = max(t.shadow, hz - max(ts - rad * sqrt(chord2), 0.0) * rise);
        }
    }
}
