// Quaking aspen (proposed ADR 0113): season of the leaves and white bark with black scars.
#include "../../ecology/shaders/season.slang"

static const uint SP_ASPEN = 6u, SP_MAPLE = 7u, SP_BIRCH = 8u, SP_CHERRY = 9u;

// Colour multiplier of one leaf (its species' summer optics in `refl`), 0 in w once it has
// fallen or not yet opened. `seed` low bits 0..16: the clone's traits.
float4 season_leaf(uint species, uint seed, float u, float3 refl, float doy)
{
    if (species < SP_ASPEN || doy <= 0.0)
        return float4(1.0, 1.0, 1.0, 1.0);
    Season s = leaf_season(seed, doy, species - SP_ASPEN);
    // Leaves turn one by one, so a crown is mottled for a week.
    float t = smoothstep(0.0, 0.3, s.turned * 1.3 - u * 1.0);
    float3 m = lerp(float3(1.0, 1.0, 1.0), float3(1.35, 1.30, 0.95), s.fresh);
    m = lerp(m, s.refl / max(refl, 0.01), t);
    return float4(m, frac(u * 7.0 + 0.37) < s.keep ? 1.0 : 0.0);
}

uint asp_hash(uint2 c, uint seed)
{
    uint x = c.x * 73856093u ^ c.y * 19349663u ^ seed;
    x ^= x >> 16; x *= 0x7feb352du; x ^= x >> 15; x *= 0x846ca68bu; x ^= x >> 16;
    return x;
}
float asp01(uint x) { return float(x & 0xffffffu) * (1.0 / 16777216.0); }

// uv: x around the stem in [0, 1), y metres along it; r stem radius (m); z height (m);
// fp pixel footprint (m); n1, n2 noises in [-1, 1] (about 20 cm and 2 cm).
// Returns albedo and relief (m, outward).
float4 aspen_bark(float2 uv, float r, float z, float fp, float n1, float n2, uint seed)
{
    float age = asp01(asp_hash(uint2(3u, 7u), seed));
    float arc = 6.2831853 * r;
    float soft = 0.004 + fp;
    // Chalky cream, greener where the cortex shows through; streaked down the stem.
    float3 pale = lerp(float3(0.58, 0.55, 0.45), float3(0.44, 0.46, 0.31), saturate(0.35 + 0.45 * n1 + 0.4 * (age - 0.5)));
    pale *= 1.0 + 0.10 * n2;
    float dark = 0.0, relief = 0.0;
    // Self-pruned branch scars: a black lens under a drooping brow, more of them lower down.
    int around = 3;
    float2 q = float2(uv.x * float(around), uv.y / 0.42);
    int2 b = int2(floor(q));
    [unroll] for (int k = 0; k < 9; ++k)
    {
        int2 c = b + int2(k % 3 - 1, k / 3 - 1);
        uint h = asp_hash(uint2(uint((c.x + around) % around), uint(c.y + 4096)), seed);
        float2 p = (float2(c) + 0.2 + 0.6 * float2(asp01(h), asp01(h * 747796405u)));
        float a = min(0.035 + 0.035 * asp01(h * 2891336453u), 0.62 * r);   // half width
        float2 d = float2((q.x - p.x) * arc / float(around), (q.y - p.y) * 0.42);
        float on = asp01(h ^ 0x5bd1e995u) < 0.62 && r > 0.03 ? 1.0 : 0.0;
        float rag = 0.012 * n2 * saturate(a * 20.0);
        float lens = length(d * float2(1.0, 1.7)) - 0.72 * a + rag;
        float x = abs(d.x) / a;
        float brow = abs(d.y - a * (0.95 - 0.85 * x * x)) - 0.16 * a * saturate(1.75 - x) + 0.5 * rag;
        brow = x > 1.7 ? 1.0 : brow;
        float cover = max(1.0 - smoothstep(-soft, soft, lens), 0.85 * (1.0 - smoothstep(-soft, soft, brow)));
        cover *= saturate(0.9 * a / soft);
        dark = max(dark, on * cover);
        relief += on * 0.006 * exp(-dot(d, d) / (a * a));
    }
    // Lenticels and small horizontal cracks.
    float fine = 1.0 - smoothstep(0.006, 0.022, fp);
    if (fine > 0.0)
    {
        int cols = max(int(arc / 0.075), 3);
        float2 g = float2(uv.x * float(cols), uv.y / 0.028);
        int2 e = int2(floor(g));
        uint h = asp_hash(uint2(uint(e.x % cols), uint(e.y + 65536)), seed + 91u);
        float2 d = (g - float2(e) - float2(0.5, 0.5) - 0.25 * (float2(asp01(h), asp01(h * 747796405u)) - 0.5)) * float2(0.075, 0.028);
        float w = 0.010 + 0.024 * asp01(h ^ 0x2545f491u);
        float dash = max(abs(d.x) - w, abs(d.y + 0.2 * d.x * n1) - 0.0016) + 0.002 * n2;
        dark = max(dark, 0.75 * fine * (asp01(h * 2891336453u) < 0.16 ? 1.0 - smoothstep(-0.5 * soft, soft, dash) : 0.0));
    }
    // Old stems furrow black from the ground up.
    float top = (0.25 + 1.6 * age * age) * saturate(r / 0.10);
    float foot = saturate((top - z) / max(0.6 * top, 0.05) + 0.7 * n1 + 0.25 * n2);
    foot *= smoothstep(1.25 * top, 0.7 * top, z);
    relief += foot * (0.004 * n1 + 0.003 * n2);
    dark = max(dark, 0.9 * foot);
    float3 black = float3(0.045, 0.040, 0.034) * (1.0 + 0.5 * n2);
    float3 alb = lerp(pale, black, saturate(dark));
    // Twigs and thin limbs keep grey-olive bark.
    alb = lerp(float3(0.20, 0.185, 0.13), alb, smoothstep(0.008, 0.03, r));
    return float4(max(alb, 0.02), relief + 0.0008 * n2);
}
