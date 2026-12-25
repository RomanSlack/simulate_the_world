// Long shadows (ADR 0170): one march from the pixel toward the sun over the height field of
// src/long_shadow.rs (ground, and the crowns that stand on it). CPU twin: Field::march.
// Included by sun_vis.slang after disc_fraction. No `continue` or `break` in the loop.

struct LongUniform
{
    float4 e;   // camera-relative ECEF to the field's frame (east, north, up); w: the camera's place
    float4 n;
    float4 u;
    float4 sun; // xyz: unit, in the frame; w: the field's strength (0: off)
    float4 window[4]; // xy: corner of cell (0, 0), m; z: cell, m; w: cells a side
    uint4 at[4];      // x: first word of the heights, y: of the crowns, z: 1 when it holds crowns
    float4 map_x; // camera-relative ECEF to the trees' sun map; zero without one
    float4 map_y;
    float4 misc;  // x: share of the summer foliage; y: the highest top of the field (m, frame)
};

[[vk::binding(15, 0)]] ConstantBuffer<LongUniform> lu;
[[vk::binding(16, 0)]] StructuredBuffer<float> field_z;     // heights, then the block tops
[[vk::binding(17, 0)]] StructuredBuffer<uint> field_crowns; // lowest and highest leaves (1/8 m), extinction (1/64 per m)

static const int FIELD_MIPS = 3;
static const int FIELD_STEPS = 128;

// First word of mip m in a window of n cells a side: 0, n^2, n^2 (1 + 1/16), ...
uint field_mip(uint n, int m)
{
    uint c = n * n;
    return m <= 0 ? 0u : (m == 1 ? c : (m == 2 ? c + (c >> 4u) : c + (c >> 4u) + (c >> 8u)));
}

float field_height(uint first, uint n, float2 c)
{
    float2 b = floor(c), f = c - b;
    uint k = first + uint(b.y) * n + uint(b.x);
    return lerp(lerp(field_z[k], field_z[k + 1u], f.x), lerp(field_z[k + n], field_z[k + n + 1u], f.x), f.y);
}

float2 field_coord(float4 w, float2 q)
{
    return (q - w.xy) / w.z - 0.5;
}

bool field_inside(float4 w, float2 c)
{
    return all(c >= 0.0) && all(c < w.w - 1.0);
}

// p: camera-relative ECEF. Returns the share of the disc over the ground's horizon (x), the
// crowns' transmission (y) and how far the field counts here (z: 0 past it, high up and at sunset).
float3 long_march(float3 p, float footprint)
{
    float3 d = lu.sun.xyz;
    float radius = su.sun.w;
    float dh = max(length(d.xy), 1e-4);
    float2 e = d.xy / dh;
    float g = d.z / dh;
    if (lu.sun.w <= 0.0 || g < 0.005)
        return float3(1.0, 1.0, 0.0);
    float3 q0 = float3(dot(p, lu.e.xyz) + lu.e.w, dot(p, lu.n.xyz) + lu.n.w, dot(p, lu.u.xyz) + lu.u.w);
    int l = 4;
    [unroll] for (int k = 3; k >= 0; k--)
    {
        float4 wk = lu.window[k];
        if (wk.z * 2.0 > footprint && field_inside(wk, field_coord(wk, q0.xy)))
            l = k;
    }
    if (l > 3)
        return float3(1.0, 1.0, 0.0);
    float4 w = lu.window[l];
    uint4 at = lu.at[l];
    float z0 = field_height(at.x, uint(w.w), field_coord(w, q0.xy));
    float h0 = max(q0.z, z0);
    const float bend = 0.13 / (2.0 * 6371000.0); // horizon.rs REFRACTION_K, R0
    float s = 2.0 * w.z;
    float horizon = -1e3, tau = 0.0;
    bool own = q0.z - z0 > 0.4; // in a crown: that crown is the trees' own shading
    int m = FIELD_MIPS;
    for (int it = 0; it < FIELD_STEPS && l < 4; it++)
    {
        float2 c = field_coord(w, q0.xy + e * s);
        if (!field_inside(w, c) || (l < 3 && radius * s > w.z))
        {
            l += 1;
            m = FIELD_MIPS;
            w = lu.window[min(l, 3)];
            at = lu.at[min(l, 3)];
        }
        else
        {
            uint n = uint(w.w);
            float ray = h0 + g * s - bend * s * s;
            float b = float(1u << uint(2 * m));
            float2 bi = floor(c / b);
            float top = 1e9;
            if (m > 0)
                top = field_z[at.x + field_mip(n, m) + uint(bi.y) * (n >> uint(2 * m)) + uint(bi.x)];
            if (ray - radius * s > top)
            {
                // clear of the whole block: on to where the ray leaves it
                float2 dc = e / w.z;
                float tx = abs(dc.x) < 1e-7 ? 1e9 : ((bi.x + (dc.x > 0.0 ? 1.0 : 0.0)) * b - c.x) / dc.x;
                float ty = abs(dc.y) < 1e-7 ? 1e9 : ((bi.y + (dc.y > 0.0 ? 1.0 : 0.0)) * b - c.y) / dc.y;
                s += max(min(tx, ty), 0.0) + 0.02 * w.z;
                m = min(m + 1, FIELD_MIPS);
                own = false;
            }
            else if (m > 0)
                m -= 1;
            else
            {
                float ds = max(w.z, 0.5 * radius * s);
                horizon = max(horizon, (field_height(at.x, n, c) - h0 + bend * s * s) / s);
                if (at.z != 0u)
                {
                    uint2 ci = uint2(c + 0.5);
                    uint k = ci.y * n + ci.x;
                    uint q = field_crowns[at.y + k];
                    float share = 0.0;
                    if (q != 0u)
                    {
                        float over = ray - field_z[at.x + k];
                        float low = float(q & 255u) / 8.0, high = float((q >> 8u) & 255u) / 8.0;
                        float half_rise = 0.5 * max(g * ds, 0.25);
                        share = max(min(over + half_rise, high) - max(over - half_rise, low), 0.0) / (2.0 * half_rise);
                    }
                    own = own && share > 0.0 && s < 14.0;
                    if (!own)
                        tau += float((q >> 16u) & 255u) / 64.0 * share * ds * sqrt(1.0 + g * g);
                }
                s += ds;
                m = 1;
            }
            if (tau * lu.misc.x > 6.0 || h0 + (g - radius) * s - bend * s * s > lu.misc.y)
                l = 4;
        }
    }
    return float3(disc_fraction((atan(g) - atan(horizon)) / radius), exp(-tau * lu.misc.x), lu.sun.w * smoothstep(0.005, 0.015, g));
}
