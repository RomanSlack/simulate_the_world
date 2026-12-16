// Spike S2: procedural terrain heightfield in Slang.
//
// 8-octave gradient-noise fBm over a size x size grid. Every random value is a
// pure function of integer lattice coordinates and a seed (no float hashing),
// so the only float math is interpolation. Must stay algorithmically identical
// to terrain.wgsl (the hand-written baseline).

struct Params
{
    int2 origin; // world sample coordinate of grid cell (0, 0)
    uint seed;
    uint size;   // grid edge in samples (4096)
};

[[vk::binding(0, 0)]] ConstantBuffer<Params> params;
[[vk::binding(1, 0)]] RWStructuredBuffer<float> heights;

static const uint OCTAVES = 8;
static const uint BASE_SHIFT = 10; // octave 0 lattice period = 1024 samples

uint hash3(uint x, uint y, uint s)
{
    uint h = (x * 0x8da6b343u) ^ (y * 0xd8163841u) ^ (s * 0xcb1ab31fu);
    h ^= h >> 16;
    h *= 0x7feb352du;
    h ^= h >> 15;
    h *= 0x846ca68bu;
    h ^= h >> 16;
    return h;
}

// Gradient with components in [-1, 1], built exactly from 16-bit integers.
float2 gradient(uint h)
{
    return float2(float(h & 0xffffu), float(h >> 16)) * (1.0 / 32767.5) - 1.0;
}

float corner(int2 cell, int2 offs, float2 f, uint seed)
{
    int2 c = cell + offs;
    float2 g = gradient(hash3(uint(c.x), uint(c.y), seed));
    return dot(g, f - float2(offs));
}

float gradient_noise(int2 cell, float2 f, uint seed)
{
    float2 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    float n00 = corner(cell, int2(0, 0), f, seed);
    float n10 = corner(cell, int2(1, 0), f, seed);
    float n01 = corner(cell, int2(0, 1), f, seed);
    float n11 = corner(cell, int2(1, 1), f, seed);
    float nx0 = n00 + (n10 - n00) * u.x;
    float nx1 = n01 + (n11 - n01) * u.x;
    return nx0 + (nx1 - nx0) * u.y;
}

[shader("compute")]
[numthreads(8, 8, 1)]
void main(uint3 id: SV_DispatchThreadID)
{
    if (id.x >= params.size || id.y >= params.size)
        return;
    int2 p = params.origin + int2(id.xy);
    float h = 0.0;
    float amp = 1.0;
    for (uint o = 0; o < OCTAVES; o++)
    {
        uint shift = BASE_SHIFT - o;
        int period = 1 << shift;
        int2 cell = p >> int(shift); // arithmetic shift = floor division
        float2 f = float2(p & (period - 1)) / float(period);
        h += amp * gradient_noise(cell, f, params.seed + o);
        amp *= 0.5;
    }
    heights[id.y * params.size + id.x] = h * 1500.0; // metres
}
