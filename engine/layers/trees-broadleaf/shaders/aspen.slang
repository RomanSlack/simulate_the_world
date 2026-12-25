// Quaking aspen (proposed ADR 0113): season of the leaves and white bark with black scars.
#include "../../ecology/shaders/season.slang"

static const uint SP_ASPEN = 6u, SP_MAPLE = 7u, SP_BIRCH = 8u, SP_CHERRY = 9u;

// The season of one leaf: a multiplier on its green optics, the share `turned` toward the
// autumn optics (reflectance and transmittance of the full colour), and whether it is on the
// tree. `seed` low bits 0..16: the clone's traits.
struct LeafSeason
{
    float3 fresh;
    float turned;
    float3 refl;
    float3 trans;
    bool on;
};

LeafSeason season_leaf(uint species, uint seed, float u, float doy, float elevation_m)
{
    LeafSeason o;
    o.fresh = float3(1.0, 1.0, 1.0);
    o.turned = 0.0;
    o.refl = o.trans = float3(0.0, 0.0, 0.0);
    o.on = true;
    if (species < SP_ASPEN || doy <= 0.0)
        return o;
    // Stems of one clone turn within days of each other (spread: an estimate).
    float stem = float((seed >> 16u) * 40503u & 0xffffu) / 65535.0 - 0.5;
    Season s = leaf_season(seed, doy + 6.0 * stem, species - SP_ASPEN, elevation_m);
    // Leaves turn one by one, so a crown is mottled for a week.
    o.turned = smoothstep(0.0, 0.3, s.turned * 1.3 - u * 1.0);
    o.fresh = lerp(float3(1.0, 1.0, 1.0), float3(1.12, 1.20, 0.95), s.fresh);
    o.refl = s.refl;
    o.trans = s.trans;
    o.on = frac(u * 7.0 + 0.37) < autumn_leaf_share(s.keep);
    return o;
}

uint asp_hash(uint2 c, uint seed)
{
    uint x = c.x * 73856093u ^ c.y * 19349663u ^ seed;
    x ^= x >> 16; x *= 0x7feb352du; x ^= x >> 15; x *= 0x846ca68bu; x ^= x >> 16;
    return x;
}
// A standing dead stem: 21% of Wasatch aspens over 12.7 cm (docs/research/crown-allometry.md),
// more in some clones than in others, none among saplings. CPU twin: `pass.rs`, `dead_stem`.
bool dead_stem(uint seed, float scale)
{
    uint share = asp_hash(uint2(seed & 0xffffu, 1u), 0xdeadu) & 0xffu; // 0..255 of 607: mean 21%
    return scale > 0.5 && asp_hash(uint2(seed, 2u), 0xdeadu) % 607u < share;
}

float asp01(uint x) { return float(x & 0xffffffu) * (1.0 / 16777216.0); }

// uv: x around the stem in [0, 1), y metres along it; r stem radius (m); z height (m);
// fp pixel footprint (m); n1, n2 noises in [-1, 1] (about 20 cm and 2 cm); furrow: one
// drawn out along the stem (2.5 by 18 cm).
// Returns albedo and relief (m, outward).
float4 aspen_bark(float2 uv, float r, float z, float fp, float n1, float n2, float furrow, uint seed)
{
    float age = asp01(asp_hash(uint2(3u, 7u), seed));
    float arc = 6.2831853 * r;
    float soft = 0.004 + fp;
    // Chalky cream, greener where the cortex shows through; streaked down the stem.
    float3 pale = lerp(float3(0.48, 0.445, 0.36), float3(0.37, 0.375, 0.25), saturate(0.35 + 0.45 * n1 + 0.4 * (age - 0.5)));
    pale *= 1.0 + 0.10 * n2;
    float dark = 0.0, relief = 0.0;
    // Rain streaks and grey algae run down the stem.
    pale *= 1.0 - 0.22 * smoothstep(0.1, 0.8, n1) * smoothstep(-0.2, 0.7, n2 + 0.5 * n1);
    // Self-pruned branch scars: a ragged black lens, some under a drooping brow.
    int around = 3;
    float2 q = float2(uv.x * float(around), uv.y / 0.38);
    int2 b = int2(floor(q));
    [unroll] for (int k = 0; k < 9; ++k)
    {
        int2 c = b + int2(k % 3 - 1, k / 3 - 1);
        uint h = asp_hash(uint2(uint((c.x + around) % around), uint(c.y + 4096)), seed);
        float2 p = (float2(c) + 0.1 + 0.8 * float2(asp01(h), asp01(h * 747796405u)));
        float v = asp01(h * 2891336453u);
        float a = min(0.012 + 0.062 * v * v * v, 0.6 * r);   // half width: most are small
        float2 d = float2((q.x - p.x) * arc / float(around), (q.y - p.y) * 0.38);
        float on = asp01(h ^ 0x5bd1e995u) < 0.8 && r > 0.025 ? 1.0 : 0.0;
        float rag = (0.35 * n2 + 0.25 * n1) * a;
        float flat = 1.0 + 1.6 * asp01(h ^ 0x9e3779b9u);
        float lens = length(d * float2(1.0, flat)) - 0.7 * a + rag;
        float x = abs(d.x + 0.3 * a * (v - 0.5)) / a;
        float hood = asp01(h ^ 0x2c1b3c6du) < 0.5 ? 1.0 : 0.0;
        float sag = 0.35 + 0.5 * asp01(h ^ 0x297a2d39u);
        float brow = abs(d.y - a * (0.85 / flat + 0.25 - sag * x * x)) - 0.11 * a * saturate(1.5 - x) + 0.35 * rag;
        brow = x > 1.5 ? 1.0 : brow;
        float cover = max(1.0 - smoothstep(-soft, soft, lens), 0.7 * hood * (1.0 - smoothstep(-soft, soft, brow)));
        // Under a pixel the scar keeps its mean darkness.
        cover *= saturate(1.2 * a / soft);
        dark = max(dark, on * cover);
        relief += on * 0.005 * exp(-dot(d, d) / (a * a));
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
        float w = 0.004 + 0.022 * asp01(h ^ 0x2545f491u) * asp01(h ^ 0x51ed270bu);
        float dash = max(abs(d.x) - w, abs(d.y + 0.25 * d.x * n1) - 0.0013 * (1.0 + 0.5 * n2));
        dark = max(dark, 0.75 * fine * (asp01(h * 2891336453u) < 0.16 ? 1.0 - smoothstep(-0.5 * soft, soft, dash) : 0.0));
    }
    // Fine creases round the stem, a hand apart: pale ridges with a thin shadow below.
    float crease = 1.0 - smoothstep(0.004, 0.014, fp);
    if (crease > 0.0)
    {
        float band = uv.y / 0.055 + 0.9 * n1 + 0.12 * sin(6.2831853 * uv.x + asp01(asp_hash(uint2(7u, 3u), seed)) * 6.28);
        float bf = frac(band) - 0.5;
        float line = asp01(asp_hash(uint2(uint(int(floor(band)) + 65536), 17u), seed));
        // Each crease runs part of the way round.
        float part = smoothstep(0.15, 0.75, line) * smoothstep(-0.7, 0.5, sin(6.2831853 * (uv.x + 7.0 * line)) + 0.5 * n2);
        pale *= 1.0 - 0.16 * crease * part * (1.0 - smoothstep(0.02, 0.09, abs(bf)));
        relief += 0.0004 * crease * part * (1.0 - smoothstep(0.0, 0.16, abs(bf - 0.07)));
    }
    // Old stems furrow black from the ground up.
    float top = (0.55 + 1.7 * age * age) * saturate(r / 0.10);
    float foot = saturate((top - z) / max(0.6 * top, 0.05) + 0.7 * n1 + 0.7 * furrow);
    foot *= 1.0 - smoothstep(0.7 * top, 1.25 * top, z);
    relief += foot * (0.009 * furrow + 0.0015 * n2);
    dark = max(dark, 0.9 * foot);
    float3 black = lerp(float3(0.045, 0.040, 0.034), float3(0.135, 0.120, 0.098), foot * smoothstep(-0.05, 0.6, furrow)) * (1.0 + 0.3 * n2);
    float3 alb = lerp(pale, black, saturate(dark));
    // Twigs and thin limbs keep grey-olive bark.
    alb = lerp(float3(0.20, 0.185, 0.13), alb, smoothstep(0.008, 0.03, r));
    return float4(max(alb, 0.02), relief + 0.0008 * n2);
}
