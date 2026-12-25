// The shared wind field (layers/wind, ADR 0100). A pure function of position, world clock and
// seed, evaluated where a plant stands. CPU side: apps/stw/src/wind.rs `field_rows`.
//
//   float4 wind[WIND_ROWS]:
//     0, 1  xyz: camera-relative ECEF metres to map metres east, north; w: mean wind (m/s)
//     2..4  this frame's lattice of eddy size k at the camera: xy fraction, zw integer cell
//     5..7  the same for the previous frame (motion vectors)
//     8     x, y: world clock this and the previous frame (s, wrapped at WIND_CLOCK),
//           z: mean speed (m/s), w: unused
//
// Three sizes of eddy travel downwind, each at its own share of the mean speed, so a gust front
// crosses the meadow while its detail changes. Cells come from integer hashing only.
#ifndef STW_WIND
#define STW_WIND

static const uint WIND_ROWS = 9u;
static const float WIND_CLOCK = 512.0;
static const float WIND_TAU = 6.2831853;
static const float3 WIND_INV_CELL = float3(1.0 / 74.0, 1.0 / 27.0, 1.0 / 9.0); // cells (m)
static const float3 WIND_CARRY = float3(1.0, 0.85, 0.7); // travel speed over the mean wind
static const float3 WIND_AMP = float3(1.05, 0.75, 0.45); // on noise of RMS 0.23

uint2 wind_hash(uint2 v)
{
    v = v * 1664525u + 1013904223u;
    v.x += v.y * 1664525u;
    v.y += v.x * 1664525u;
    v ^= v >> 16u;
    v.x += v.y * 1664525u;
    v.y += v.x * 1664525u;
    return v ^ (v >> 16u);
}

// Two independent gradient noises: along and across the wind.
float2 wind_eddy(float4 lattice, float2 d, uint k)
{
    float2 x = lattice.xy + d * WIND_INV_CELL[k];
    float2 c = floor(x);
    float2 f = x - c;
    float2 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    int2 cell = int2(lattice.zw) + int2(c);
    float2 s = float2(0.0, 0.0);
    [unroll] for (int j = 0; j < 4; j++)
    {
        int2 b = int2(j & 1, j >> 1);
        uint2 h = wind_hash(uint2((cell + b) & 4095) + (k + 1u) * uint2(8192u, 40960u));
        float4 g = float4(h & 0xffffu, h >> 16u) * (2.0 / 65535.0) - 1.0;
        float2 r = f - float2(b);
        float w = (b.x == 1 ? u.x : 1.0 - u.x) * (b.y == 1 ? u.y : 1.0 - u.y);
        s += w * float2(dot(g.xy, r), dot(g.zw, r));
    }
    return s;
}

// Wind (m/s toward east, north) felt at `p` (camera-relative ECEF, m) by something that answers
// with a first-order lag of `lag` seconds: small fast eddies pass a slow crown unnoticed.
float2 wind_velocity(float4 w[WIND_ROWS], float3 p, uint prev, float lag)
{
    float2 mean = float2(w[0].w, w[1].w);
    float speed = w[8].z;
    if (speed < 0.01)
        return float2(0.0, 0.0);
    float2 d = float2(dot(w[0].xyz, p), dot(w[1].xyz, p));
    float2 n = float2(0.0, 0.0);
    [unroll] for (uint k = 0u; k < 3u; k++)
    {
        float a = WIND_TAU * speed * WIND_CARRY[k] * WIND_INV_CELL[k] * lag * 0.5;
        n += wind_eddy(w[2u + 3u * prev + k], d, k) * (WIND_AMP[k] * rsqrt(1.0 + a * a));
    }
    // Gusts are sharper than lulls (positive skew inside canopies), mean about 1.
    float gust = 0.95 * exp(1.35 * n.x);
    return mean * gust + float2(-mean.y, mean.x) * (0.6 * n.y);
}

// Unit oscillation (sin, cos) at about `hz`, snapped so that the clock's wrap is seamless.
float2 wind_beat(float4 w[WIND_ROWS], uint prev, float hz, float phase)
{
    float t = prev == 0u ? w[8].x : w[8].y;
    float a = WIND_TAU * frac(t * (round(hz * WIND_CLOCK) / WIND_CLOCK) + phase);
    return float2(sin(a), cos(a));
}
#endif
