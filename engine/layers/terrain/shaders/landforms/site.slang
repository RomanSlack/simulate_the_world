// The same as src/landforms/site.rs (ADR 0350, proposed): what a landform generator is told about a
// place. Integers are bit for bit those of the Rust; tools/landform-agree checks both on random places.
// 32-bit integers only. A form lives in a namespace of its own file: `ledges::raw(s, seed)`.
#pragma once

static const uint COARSE = 18;
static const uint SHIFT = 32 - COARSE;

static const uint QUARTZITE = 0, GRANITE = 1, LIMESTONE = 2, SHALE = 3, TILL = 4;
static const uint COLLUVIUM = 5, ALLUVIUM = 6, LAKE_BEDS = 7, PLAYA = 8, SAND = 9;

struct Site
{
    uint face, i, j;
    float2 metric_i, metric_j; // metres (east, north) per level-18 cell along i and along j
    float elev;
    float2 grad, curv;
    float twist;
    float area, above_channel, cliff_above;
    uint ground;
    float rock;

    uint2 cell(uint level) { return uint2(i, j) >> (32 - level); }
    float2 uv(uint level)
    {
        uint s = 32 - level;
        return float2(uint2(i, j) & ((1u << s) - 1u)) / float(1u << s);
    }
    // Cell k (0 to 8) of the 3 x 3 around the place.
    uint2 around(uint level, uint k) { return cell(level) + uint2(k % 3, k / 3) - 1u; }
    // Metres from the middle of any cell of `level` (31 or coarser).
    float2 from_cell(uint level, uint2 c)
    {
        uint s = 32 - level;
        int2 d = int2(uint2(i, j) - (c << s) - (1u << (s - 1)));
        float2 a = float2(d) / float(1u << SHIFT);
        return a.x * metric_i + a.y * metric_j;
    }
    float width(uint level)
    {
        float area = abs(metric_i.x * metric_j.y - metric_i.y * metric_j.x);
        return area / max(length(metric_i), length(metric_j)) * exp2(float(COARSE) - float(level));
    }
    float slope() { return length(grad); }
    float2 down()
    {
        float s = slope();
        return s < 1e-6 ? float2(0.0) : -grad / s;
    }
    // The place moved by whole level-32 steps.
    Site moved(int2 d)
    {
        float2 a = float2(d) / float(1u << SHIFT);
        float2 x = a.x * metric_i + a.y * metric_j;
        float2 f = down();
        float2 p = float2(dot(x, f), x.y * f.x - x.x * f.y);
        float2 g = curv * p + twist * p.yx;
        float rise = dot(grad, x) + 0.5 * dot(g, p);
        Site r = this;
        r.i = i + uint(d.x);
        r.j = j + uint(d.y);
        r.elev = elev + rise;
        r.above_channel = max(above_channel + rise, 0.0);
        r.grad = grad + float2(g.x * f.x - g.y * f.y, g.x * f.y + g.y * f.x);
        return r;
    }
    float face_fade()
    {
        uint2 v = uint2(i, j);
        float2 t = min(float2(min(v, ~v)) / float(1u << SHIFT), 1.0);
        t = t * t * (3.0 - 2.0 * t);
        return t.x * t.y;
    }
};

uint4 pcg4d(uint4 v)
{
    v = v * 1664525u + 1013904223u;
    v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z;
    v ^= v >> 16u;
    v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z;
    return v;
}

uint4 hash(uint4 seed, uint face, uint level, uint2 c, uint stream)
{
    return pcg4d(pcg4d(uint4(seed.x ^ c.x, seed.y ^ c.y, seed.z ^ (face | level << 8), seed.w ^ stream)));
}

float unit(uint w) { return float(w >> 8) / 16777216.0; }

// smooth(a, b, x) of the generators. Unlike smoothstep it is defined for a > b.
float ramp(float a, float b, float x)
{
    float t = clamp((x - a) / (b - a), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

// ---- the zero mean over a level-18 cell
interface IForm { static float raw(Site s, uint4 seed); }

// Place k (0 to 63) of the cell, in level-32 steps from its corner.
uint2 mean_at(uint k)
{
    return uint2(k << 8 | (k * 27 & 63) << 2 | 2, (k * 19 & 63) << 8 | (k * 45 & 63) << 2 | 2);
}
// What of the cell's mean is taken out at this place. Compute the mean once per cell, not per vertex.
float mean_share(Site s)
{
    float2 t = s.uv(COARSE);
    float2 k = 30.0 * t * t * (1.0 - t) * (1.0 - t);
    return k.x * k.y;
}
float zero_mean<F : IForm>(Site s, uint4 seed)
{
    const uint low = (1u << SHIFT) - 1u;
    int2 here = int2(uint2(s.i, s.j) & low);
    float m = 0.0;
    for (uint k = 0; k < 64; k++)
    {
        Site p = s.moved(int2(mean_at(k)) - here);
        m += F.raw(p, seed) * p.face_fade();
    }
    return F.raw(s, seed) * s.face_fade() - m / 64.0 * mean_share(s);
}
