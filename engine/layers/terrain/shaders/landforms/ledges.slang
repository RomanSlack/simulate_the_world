// The same as src/landforms/ledges.rs, which explains it: ledges on bedded rock (form-ledges).
#pragma once
#include "site.slang"

namespace ledges
{
static const uint STREAM = 3 * 256;
static const uint HOME = 14;
static const float SEAM = 0.03;
static const float BEDS[5] = { 36.0, 16.0, 6.0, 2.2, 0.8 };
static const float MOVES[5] = { 1.8, 1.8, 0.65, 0.5, 0.4 };
static const uint BENDS[5] = { 17, 18, 20, 21, 23 };
static const float BEND = 0.30, PROUD = 0.08, RISER = 0.22, TREAD = 0.58, STEEPEST = 5.0, BRICK = 0.8;
// PAGE of the Rust
static const float CELL = 1.2, HALF_HELD = 80.0;

float lacks(float wave)
{
    float r = wave / HALF_HELD;
    return 1.0 / sqrt(1.0 + (r * r) * (r * r));
}

struct Slab { float lo, hi; uint4 own, next; };
Slab slab(float x, uint4 seed, uint face, uint key, uint stream, float uneven)
{
    int k = int(floor(x));
    uint4 w = hash(seed, face, 0, uint2(uint(k), key), stream);
    float e = float(k) + uneven * unit(w.x);
    bool below = x < e;
    int o = below ? k - 1 : k + 1;
    uint4 v = hash(seed, face, 0, uint2(uint(o), key), stream);
    float f = float(o) + uneven * unit(v.x);
    Slab r;
    r.lo = below ? f : e;
    r.hi = below ? e : f;
    r.own = below ? v : w;
    r.next = below ? w : v;
    return r;
}

float3 wander(Site s, uint4 seed, uint level, uint stream)
{
    uint2 c = s.cell(level);
    float2 t = s.uv(level);
    t = t * t * (3.0 - 2.0 * t);
    float3 r = float3(0.0);
    for (uint k = 0; k < 4; k++)
    {
        uint2 o = uint2(k & 1, k >> 1);
        float w = (o.x == 0 ? 1.0 - t.x : t.x) * (o.y == 0 ? 1.0 - t.y : t.y);
        uint4 h = hash(seed, s.face, level, c + o, stream);
        r += w * (2.0 * float3(unit(h.x), unit(h.y), unit(h.z)) - 1.0);
    }
    return r;
}

// What the sets so far have made of the ground: x height added, y how much of a tread this is.
float2 set(float2 now, Site s, uint4 seed, float2 p, float3 n, float2 along, float2 bend, uint key, uint stream, float thick, float amount)
{
    float slope = s.slope();
    float2 g = n.xy + n.z * s.grad;
    float rate = max(length(g), 1e-3);
    float sine = rate / sqrt(1.0 + slope * slope);
    float run = thick / rate;
    float live = amount * ramp(0.08, 0.6, sine) * ramp(56.0, 28.0, run) * lacks(run) * ramp(1.5 * CELL, 3.0 * CELL, run);
    if (live > 0.0)
    {
        float q = (n.x * p.x + n.y * p.y + n.z * s.elev + bend.x) / thick;
        float c = (dot(along, p) + bend.y) / (BRICK * thick);
        Slab bed = slab(q, seed, s.face, key, stream, 0.9);
        float size = (bed.hi - bed.lo) * thick;
        float t = (q - bed.lo) / (bed.hi - bed.lo);
        c += 1.7 * (unit(bed.own.z) - 0.5) * (t - 0.5) * size / (BRICK * thick);
        Slab brick = slab(c, seed, s.face, bed.own.y, stream + 1, 0.5);
        float x = (c - brick.lo) / (brick.hi - brick.lo);
        uint4 edge = x < 0.5 ? brick.own : brick.next;
        float side = 0.5 - abs(x - 0.5);
        float near = ramp(0.38, 0.0, side);
        float strong = min(live * lerp(ramp(0.0, 0.6, unit(brick.own.y)), 0.5 * unit(edge.z), near), 1.0);
        float move = strong * max(1.0 - TREAD / slope, 0.0);
        float gain = dot(s.grad, g) / (rate * rate);
        float wide = min(max(max(RISER, 1.2 * CELL * rate / size), 1.5 * move * abs(gain) * rate / max(STEEPEST - slope, 0.5)), 0.95);
        float place = 0.5 + 0.45 * (1.0 - wide) * (2.0 * lerp(unit(brick.own.w), unit(edge.w), near) - 1.0);
        float r = clamp((t - place) / wide + 0.5, 0.0, 1.0);
        float inner = 0.5 - abs(t - 0.5);
        float proud = PROUD * min(live, 1.0) * size * (2.0 * unit(brick.own.z) - 1.0) * ramp(0.0, 0.30, side) * ramp(0.0, 0.30, inner);
        now.x += move * gain * size * (r * r * (3.0 - 2.0 * r) - t) + proud;
        now.y = max(now.y, strong * ramp(0.0, 0.25, inner) * ramp(0.10, 0.40, abs(t - place)));
    }
    return now;
}

// How strongly beds show, by ground.
float shows(uint ground)
{
    return ground == QUARTZITE ? 1.0 : ground == LIMESTONE ? 1.25 : ground == SHALE ? 0.3 : 0.0;
}
// Share of the neighbour across the nearest edge, and which one.
float seam(float t, out int d)
{
    d = t < 0.5 ? -1 : 1;
    return 0.5 * (t < 0.5 ? ramp(SEAM, 0.0, t) : ramp(1.0 - SEAM, 1.0, t));
}

float raw(Site s, uint4 seed)
{
    float show = shows(s.ground);
    float rock = clamp(s.rock, 0.0, 1.0);
    float slope = s.slope();
    float dh = 0.0;
    if (show * rock > 0.0 && slope > TREAD)
    {
        // The unit vectors of the Rust to the last bit: dip 18.0 toward 350.0, else 52.7 toward 340.1.
        bool lime = s.ground == LIMESTONE;
        float3 bed = lime ? float3(-0.053660322, 0.30432233, 0.95105654) : float3(-0.2707628, 0.74797434, 0.6059884);
        float2 strike = lime ? float2(-0.9848077, -0.17364845) : float2(-0.9402882, -0.34037942);
        float3 cross_ = lime ? float3(0.1651495, -0.93660784, 0.309017) : float3(0.20626597, -0.5698037, 0.7954735);
        float3 w[5];
        for (uint k = 0; k < 5; k++) w[k] = wander(s, seed, BENDS[k], STREAM + 128 + k);
        float lumps = 0.45 * w[0].z + 0.40 * w[1].z + 0.25 * w[2].z;
        float cut = 0.15 * log(max(1.0 - rock, 0.01) / max(rock, 0.01));
        float bare = ramp(-0.18, 0.18, lumps - cut) * ramp(TREAD, TREAD + 0.12, slope);
        uint2 home = s.cell(HOME);
        float2 uv = s.uv(HOME);
        int di, dj;
        float wi = seam(uv.x, di), wj = seam(uv.y, dj);
        for (uint n = 0; n < 4; n++)
        {
            bool a = (n & 1) != 0, b = (n & 2) != 0;
            float share = (a ? wi : 1.0 - wi) * (b ? wj : 1.0 - wj);
            if (share > 0.0)
            {
                uint2 c = home + uint2(a ? uint(di) : 0u, b ? uint(dj) : 0u);
                float2 p = s.from_cell(HOME, c);
                uint key = hash(seed, s.face, HOME, c, STREAM).x;
                float2 now = float2(0.0), bend = float2(0.0);
                for (uint m = 0; m < 5; m++)
                {
                    float thick = BEDS[m];
                    bend += BEND * thick * w[m].xy;
                    float3 fray = w[min(m + 1, 4)];
                    float2 edge = bend + thick * float2(0.14 * fray.y, 0.3 * fray.x);
                    float amount = MOVES[m] * show * bare * (1.0 - 0.8 * now.y);
                    uint st = STREAM + m * 8;
                    now = set(now, s, seed, p, bed, strike, edge, key, st, thick, amount);
                    now = set(now, s, seed, p, cross_, strike, edge.yx, key, st + 4, thick, 0.35 * amount);
                }
                dh += share * now.x;
            }
        }
    }
    return dh;
}

float weight(Site s)
{
    return min(shows(s.ground), 1.0) * ramp(0.50, 0.68, s.slope()) * ramp(0.02, 0.15, s.rock);
}
}
