// The kind of a crown (ADR 0251); CPU twin and table layout: src/mix.rs. Reads the words behind the
// cover grid in `cover_grid`: a mix row per cell, then 64 slots per row and height class, their
// normalisers, the kinds' sizes, and their canopy colours of the day per elevation band.
static const uint KT_KINDS = 20u;
static const uint KT_BANDS = 12u;
static const uint KT_ROWS = 217u;
static const uint KT_NORM = KT_ROWS * 64u;
static const uint KT_SIZE = KT_NORM + KT_ROWS * 20u;
static const uint KT_TINT = KT_SIZE + KT_KINDS * 8u;

// Cell of the pixel in the cover grid and its change per metre (cells), set once per pixel.
static int2 kt_cell = int2(0, 0);
static float2 kt_sub = float2(0.0, 0.0);
static float3 kt_di = float3(0.0, 0.0, 0.0);
static float3 kt_dj = float3(0.0, 0.0, 0.0);

struct KindPick
{
    uint at; // row and height class
    uint kind;
    float h; // factors on the crown's height and radius
    float r;
};

float2 kt_delta(uint3 a, uint3 b)
{
    return float2(float(int(b.y - a.y)), float(int(b.z - a.z))) / 16384.0;
}

void kind_frame(uint3 key, float3 up)
{
    kt_cell = int2(int(key.y >> 14u) - int(F.grid.y), int(key.z >> 14u) - int(F.grid.z));
    if (key.x != F.grid.x)
        kt_cell = int2(-1000000, 0);
    kt_sub = float2(float(key.y & 16383u), float(key.z & 16383u)) / 16384.0;
    float3 e = normalize(float3(-up.y, up.x, 0.0));
    float3 n = cross(up, e);
    float2 de = kt_delta(key, cube_key(normalize(up + e * 1e-4))) / 638.0; // 1e-4 of the radius: 638 m
    float2 dn = kt_delta(key, cube_key(normalize(up + n * 1e-4))) / 638.0;
    kt_di = e * de.x + n * dn.x;
    kt_dj = e * de.y + n * dn.y;
}

// The kind of a crown at q (m from the pixel) in height class `cls`; `own` its clone's or its own hash.
KindPick kind_pick(float3 q, uint cls, uint own)
{
    int2 c = kt_cell + int2(floor(kt_sub + float2(dot(kt_di, q), dot(kt_dj, q))));
    uint n = F.grid.w * F.grid2.x;
    uint row = 0u;
    if (c.x >= 0 && c.y >= 0 && c.x < int(F.grid.w) && c.y < int(F.grid2.x))
        row = cover_grid[n + uint(c.y) * F.grid.w + uint(c.x)];
    uint t = 2u * n;
    KindPick k;
    k.at = row * 4u + cls;
    uint slot = own & 63u;
    k.kind = (cover_grid[t + k.at * 16u + (slot >> 2u)] >> (8u * (slot & 3u))) & 255u;
    uint s = t + KT_SIZE + (k.kind * 4u + cls) * 2u;
    uint m = t + KT_NORM + k.at * 5u;
    k.h = asfloat(cover_grid[s]) * asfloat(cover_grid[m + 4u]);
    k.r = asfloat(cover_grid[s + 1u]) * asfloat(cover_grid[m + 3u]);
    return k;
}

// Its colour over the mean of its cell and class.
float3 kind_tint(KindPick k)
{
    uint t = 2u * F.grid.w * F.grid2.x;
    uint row = k.at >> 2u;
    if (row == 0u)
        return float3(1.0, 1.0, 1.0);
    uint c = t + KT_TINT + (((row - 1u) / 3u) % KT_BANDS * KT_KINDS + k.kind) * 3u;
    uint m = t + KT_NORM + k.at * 5u;
    return float3(asfloat(cover_grid[c]) * asfloat(cover_grid[m]), asfloat(cover_grid[c + 1u]) * asfloat(cover_grid[m + 1u]), asfloat(cover_grid[c + 2u]) * asfloat(cover_grid[m + 2u]));
}
