// Stands: GPU twin of layers/ecology/src/stand (cohort patches and the exact split of counts).
// Needs pcg4d (procgen-core's procgen.slang). Integers only: bit-identical to the CPU.
// No textures, no `break` or `continue`. Cost: one patch is 17 hashes, a full cohort of
// four levels 68; call `stand_patch` for the one level a pixel can resolve.

// base-2 logarithms in 1/256, twin of `Habit`
struct StandHabit
{
    int4 size;
    int4 stocking;
};

static const StandHabit STAND_CONIFER = { int4(96, 68, 64, 80), int4(0, 50, 150, 170) };
static const StandHabit STAND_ASPEN = { int4(70, 50, 20, 30), int4(0, 60, 190, 230) };
static const uint STAND_COHORT_LEVELS[4] = { 15u, 17u, 18u, 19u }; // about 280, 70, 35, 18 m

int stand_normal_q8(uint h)
{
    uint s = (h & 255u) + ((h >> 8) & 255u) + ((h >> 16) & 255u) + (h >> 24);
    return ((int(s) - 510) * 443) >> 8;
}

uint stand_exp2_q8(int x)
{
    x = clamp(x, -2048, 2048);
    int whole = x >> 8;
    uint f = uint(x & 255);
    uint m = 65536u + f * (168u + ((88u * f) >> 8));
    return (whole >= 0 ? m << uint(whole) : m >> uint(-whole)) >> 8;
}

int stand_value_noise(uint face, uint x, uint y, uint shift, uint seed)
{
    uint ci = x >> shift, cj = y >> shift;
    uint fx = (x >> (shift - 6u)) & 63u, fy = (y >> (shift - 6u)) & 63u;
    uint w = face | (shift << 8);
    uint a = pcg4d(uint4(ci, cj, w, seed)).x & 1023u;
    uint b = pcg4d(uint4(ci + 1u, cj, w, seed)).x & 1023u;
    uint c = pcg4d(uint4(ci, cj + 1u, w, seed)).x & 1023u;
    uint d = pcg4d(uint4(ci + 1u, cj + 1u, w, seed)).x & 1023u;
    return int((a * (64u - fx) * (64u - fy) + b * fx * (64u - fy) + c * (64u - fx) * fy + d * fx * fy) >> 12) - 512;
}

// Hash of the patch of `level` (at most 22) that owns a point (finest units).
uint4 stand_patch(uint seed, uint face, uint i, uint j, uint level)
{
    uint sh = 22u - level;
    uint px = i >> sh, py = j >> sh;
    uint s = seed ^ (level << 24);
    int x = int(px) + ((stand_value_noise(face, px, py, 9u, s ^ 1u) * 3) >> 2);
    int y = int(py) + ((stand_value_noise(face, px, py, 9u, s ^ 2u) * 3) >> 2);
    int ci = x >> 10, cj = y >> 10;
    int best = 0x7fffffff;
    uint4 own = uint4(0u, 0u, 0u, 0u);
    for (int q = 0; q < 9; q++)
    {
        int a = ci + q % 3 - 1, b = cj + q / 3 - 1;
        uint4 h = pcg4d(uint4(uint(a), uint(b), face | (level << 8), seed));
        int dx = (a << 10) + int(h.x & 1023u) - x, dy = (b << 10) + int((h.x >> 10) & 1023u) - y;
        int d = dx * dx + dy * dy;
        if (d < best)
        {
            best = d;
            own = h;
        }
    }
    return own;
}

// x: size of the cohort, y: its stocking (base-2 logarithms in 1/256, mean 0).
int2 stand_cohort(StandHabit habit, uint seed, uint face, uint i, uint j)
{
    int2 o = int2(0, 0);
    for (int k = 0; k < 4; k++)
    {
        uint4 h = stand_patch(seed, face, i, j, STAND_COHORT_LEVELS[k]);
        o.x += (stand_normal_q8(h.y) * habit.size[k]) >> 8;
        o.y += (stand_normal_q8(h.z) * habit.stocking[k]) >> 8;
    }
    return o;
}

// Shares n (at most 1024) among four children by weight, none above its capacity.
uint4 stand_split(uint n, uint4 w, uint4 cap, uint hash)
{
    uint got[4] = { 0u, 0u, 0u, 0u };
    uint left = n;
    for (uint round = 0u; round < 4u; round++)
    {
        if (left > 0u)
        {
            uint v[4];
            uint any_w = 0u, top = 0u;
            for (int k = 0; k < 4; k++)
            {
                v[k] = cap[k] > got[k] ? w[k] : 0u;
                any_w |= v[k];
            }
            for (int k = 0; k < 4; k++)
            {
                v[k] = any_w != 0u ? v[k] : cap[k] - got[k];
                top |= v[k];
            }
            uint bits = top == 0u ? 0u : firstbithigh(top) + 1u;
            uint drop = bits > 18u ? bits - 18u : 0u;
            uint total = 0u;
            for (int k = 0; k < 4; k++)
            {
                v[k] = v[k] > 0u ? max(v[k] >> drop, 1u) : 0u;
                total += v[k];
            }
            uint h = round == 0u ? hash : (hash << (8u * round)) | (hash >> (32u - 8u * round));
            uint flip = h & 3u;
            uint acc = (h >> 2) % total;
            for (uint q = 0u; q < 4u; q++)
            {
                uint k = q ^ flip;
                uint next = acc + left * v[k];
                got[k] += min(next / total - acc / total, cap[k] - got[k]);
                acc = next;
            }
            left = n - (got[0] + got[1] + got[2] + got[3]);
        }
    }
    return uint4(got[0], got[1], got[2], got[3]);
}
