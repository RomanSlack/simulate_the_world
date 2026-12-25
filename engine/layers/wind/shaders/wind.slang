// The shared wind field (layers/wind, ADR 0100). A pure function of position, world clock and
// seed, evaluated where a plant stands. CPU side: `field_rows` in src/lib.rs.
//
//   float4 wind[WIND_ROWS]:
//     0, 1  xyz: camera-relative ECEF metres to map metres east, north; w: mean wind (m/s)
//     2..4  this frame's lattice of eddy size k at the camera: xy fraction, zw integer cell
//     5..7  the same for the previous frame (motion vectors)
//     8     x, y: world clock this and the previous frame (s, wrapped at WIND_CLOCK),
//           z: mean speed (m/s), w: metres north to the nearest whole parallel
//     9, 10 relative ECEF to cells of the terrain exposure grid, w: the camera's place in it
//     11    beyond that parallel: xyz lattice shift per eddy size (cells), w east scale
//     12..119 36 by 36 cells of about 150 m, fixed to the planet: 12 to a row, three bytes to
//           a float, each 170 * (exposure - 0.4)
//     120   x: tan(latitude) over the Earth's radius (1/m)
//
// Three sizes of eddy travel downwind, each at its own share of the mean speed, so a gust front
// crosses the meadow while its detail changes. Cells come from integer hashing only.
#ifndef STW_WIND
#define STW_WIND

static const uint WIND_ROWS = 128u;
static const uint WIND_GRID = 36u;
static const float WIND_CLOCK = 512.0;
static const float WIND_TAU = 6.2831853;
static const float3 WIND_INV_CELL = float3(1.0 / 74.0, 1.0 / 27.0, 1.0 / 9.0); // cells (m)
static const float3 WIND_CARRY = float3(1.0, 0.85, 0.7); // travel speed over the mean wind
static const float3 WIND_AMP = float3(1.05, 0.75, 0.45); // on noise of RMS 0.17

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

// Two independent gradient noises: along and across the wind. xy: at `d`; zw: at a point
// `shift` cells away in the same lattice, for the price of one set of hashes.
float4 wind_eddy2(float4 lattice, float2 d, float2 shift, uint k)
{
    float2 x = lattice.xy + d * WIND_INV_CELL[k];
    float2 c = floor(x);
    float2 f = x - c;
    float2 f2 = f + shift;
    float2 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    float2 u2 = f2 * f2 * f2 * (f2 * (f2 * 6.0 - 15.0) + 10.0);
    int2 cell = int2(lattice.zw) + int2(c);
    float4 s = float4(0.0, 0.0, 0.0, 0.0);
    [unroll] for (int j = 0; j < 4; j++)
    {
        int2 b = int2(j & 1, j >> 1);
        uint2 h = wind_hash(uint2((cell + b) & 4095) + (k + 1u) * uint2(8192u, 40960u));
        float4 g = float4(h & 0xffffu, h >> 16u) * (2.0 / 65535.0) - 1.0;
        float2 r = f - float2(b);
        float2 r2 = f2 - float2(b);
        float w = (b.x == 1 ? u.x : 1.0 - u.x) * (b.y == 1 ? u.y : 1.0 - u.y);
        float w2 = (b.x == 1 ? u2.x : 1.0 - u2.x) * (b.y == 1 ? u2.y : 1.0 - u2.y);
        s += float4(w * float2(dot(g.xy, r), dot(g.zw, r)), w2 * float2(dot(g.xy, r2), dot(g.zw, r2)));
    }
    return s;
}
float2 wind_eddy(float4 lattice, float2 d, uint k) { return wind_eddy2(lattice, d, float2(0.0, 0.0), k).xy; }

// Terrain exposure of one cell. CPU twin: `exposure_at` in src/lib.rs.
float wind_cell(float4 w[WIND_ROWS], uint2 c)
{
    uint i = c.y * WIND_GRID + c.x;
    uint three = uint(w[12u + i / 12u][(i / 3u) & 3u]);
    return 0.4 + float((three >> (8u * (i % 3u))) & 255u) * (1.0 / 170.0);
}

// Share of the mean wind reaching the ground's shape at `p`: over 1 on ridges, under 1 in
// hollows. A function of the place alone, wherever `wind_drawn` is over 0.
float wind_exposure(float4 w[WIND_ROWS], float3 p)
{
    float2 d = float2(dot(w[9].xyz, p), dot(w[10].xyz, p));
    float2 q = clamp(d + float2(w[9].w, w[10].w), 0.0, float(WIND_GRID) - 1.0001);
    uint2 a = uint2(q);
    float2 f = frac(q);
    return lerp(lerp(wind_cell(w, a), wind_cell(w, a + uint2(1u, 0u)), f.x),
                lerp(wind_cell(w, a + uint2(0u, 1u)), wind_cell(w, a + uint2(1u, 1u)), f.x), f.y);
}

// Share of a plant's motion that is drawn: 1 up to about 2 km from the camera, 0 past 2.4 km,
// where the exposure grid ends. At 1.6 km a 25 m tree top stays within 0.34 pixels of its rest (p99 in the 4 m/s breeze, 60 degree
// lens, 1080 rows; tests/contract.rs). It scales what is drawn, never the wind itself.
float wind_drawn(float4 w[WIND_ROWS], float3 p)
{
    float cells = max(max(abs(dot(w[9].xyz, p)), abs(dot(w[10].xyz, p))), length(p) * (1.0 / 150.0));
    return 1.0 - smoothstep(13.0, 16.0, cells);
}

// Map metres of `p` from the camera (xy), 1 beyond the nearest whole parallel (z), and the
// strength of gusts (w). The map changes at each parallel, so gusts fade out just there.
float4 wind_map(float4 w[WIND_ROWS], float3 p)
{
    float2 d = float2(dot(w[0].xyz, p), dot(w[1].xyz, p));
    d += w[120].x * d.x * float2(d.y, -0.5 * d.x); // meridians converge, parallels bend
    float y = w[8].w;
    bool over = y > 0.0 ? d.y > y : d.y <= y;
    return float4(over ? d.x * w[11].w : d.x, d.y, over ? 1.0 : 0.0, smoothstep(0.0, 60.0, abs(d.y - y)));
}
float4 wind_lattice(float4 w[WIND_ROWS], uint prev, uint k, float over)
{
    float4 l = w[2u + 3u * prev + k];
    float shift = over * w[11][k];
    return l + float4(frac(shift), 0.0, floor(shift), 0.0);
}

// Wind (m/s toward east, north) felt at `p` (camera-relative ECEF, m) by something that answers
// with a first-order lag of `lag` seconds: small fast eddies pass a slow crown unnoticed.
float2 wind_velocity(float4 w[WIND_ROWS], float3 p, uint prev, float lag)
{
    float2 mean = float2(w[0].w, w[1].w);
    float speed = w[8].z;
    if (speed < 0.01)
        return float2(0.0, 0.0);
    float4 at = wind_map(w, p);
    float2 d = at.xy;
    float2 dir = mean / speed;
    float3 slow = WIND_TAU * speed * WIND_CARRY * WIND_INV_CELL * lag * 0.5;
    float3 amp = WIND_AMP / sqrt(1.0 + slow * slow);
    // Gust fronts: two samples across the wind make them long, and moving the crests forward
    // steepens the leading edge and leaves a slow lull behind.
    float4 l0 = wind_lattice(w, prev, 0u, at.z);
    float2 side = float2(-dir.y, dir.x) * 30.0;
    float2 a = wind_eddy(l0, d + side, 0u);
    float2 b = wind_eddy(l0, d - side - dir * (67.0 * a.x), 0u);
    float2 n = (a + b) * (0.8 * amp.x);
    n += wind_eddy(wind_lattice(w, prev, 1u, at.z), d - dir * (37.0 * a.x), 1u) * amp.y;
    n += wind_eddy(wind_lattice(w, prev, 2u, at.z), d, 2u) * amp.z;
    n *= at.w;
    // Gusts are sharper than lulls (positive skew inside canopies), mean about 1.
    float gust = 0.95 * exp(1.35 * n.x);
    return (mean * gust + float2(-mean.y, mean.x) * (0.6 * n.y)) * wind_exposure(w, p);
}

// `wind_velocity` of this frame (xy) and the last (zw) at about the price of one. The air moves
// a small part of a cell per frame; after a jump of the clock both are this frame's.
float4 wind_pair(float4 w[WIND_ROWS], float3 p, float lag)
{
    float2 mean = float2(w[0].w, w[1].w);
    float speed = w[8].z;
    if (speed < 0.01)
        return float4(0.0, 0.0, 0.0, 0.0);
    float4 at = wind_map(w, p);
    float2 d = at.xy;
    float2 dir = mean / speed;
    float3 slow = WIND_TAU * speed * WIND_CARRY * WIND_INV_CELL * lag * 0.5;
    float3 amp = WIND_AMP / sqrt(1.0 + slow * slow);
    float2 e[3];
    float most = 0.0;
    [unroll] for (uint k = 0u; k < 3u; k++)
    {
        e[k] = (w[5u + k].zw - w[2u + k].zw) + (w[5u + k].xy - w[2u + k].xy);
        most = max(most, max(abs(e[k].x), abs(e[k].y)));
    }
    // The hashes of one cell serve both frames, so the noise is extrapolated past its border:
    // good to a quarter of a cell, wild beyond.
    float near_by = most < 0.25 ? 1.0 : 0.0;
    e[0] *= near_by;
    e[1] *= near_by;
    e[2] *= near_by;
    // The steps of wind_velocity, for both frames.
    float2 side = float2(-dir.y, dir.x) * 30.0;
    float4 l0 = wind_lattice(w, 0u, 0u, at.z);
    float4 a = wind_eddy2(l0, d + side, e[0], 0u);
    float2 drift = dir * (a.x - a.z);
    float4 n = (a + wind_eddy2(l0, d - side - dir * (67.0 * a.x), e[0] + drift * (67.0 * WIND_INV_CELL.x), 0u)) * (0.8 * amp.x);
    n += wind_eddy2(wind_lattice(w, 0u, 1u, at.z), d - dir * (37.0 * a.x), e[1] + drift * (37.0 * WIND_INV_CELL.y), 1u) * amp.y;
    n += wind_eddy2(wind_lattice(w, 0u, 2u, at.z), d, e[2], 2u) * amp.z;
    n *= at.w;
    float2 gust = 0.95 * exp(1.35 * n.xz);
    float2 across = float2(-mean.y, mean.x) * 0.6;
    return float4(mean * gust.x + across * n.y, mean * gust.y + across * n.w) * wind_exposure(w, p);
}

// Unit oscillation (sin, cos) at about `hz`, snapped so that the clock's wrap is seamless.
float2 wind_beat(float4 w[WIND_ROWS], uint prev, float hz, float phase)
{
    float t = prev == 0u ? w[8].x : w[8].y;
    float a = WIND_TAU * frac(t * (round(hz * WIND_CLOCK) / WIND_CLOCK) + phase);
    return float2(sin(a), cos(a));
}
#endif
