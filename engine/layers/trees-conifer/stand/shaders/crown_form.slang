// The shape of one conifer's crown, for every form it is drawn in: the traced far crown
// (spires.slang) and the near instances (shoots.slang). With `cr` 0 a crown is its species' round
// profile (near.rs `crown_radius`); else `cr` is what its neighbours left it (ADR 0178,
// src/crowns.rs `Crown::pack`). Plain functions of numbers: tests/crown_form.rs compiles this
// text as C++, so no swizzles, `out` or `inout` here.

// near.rs `outline`: exponents of z and 1 - z, and 1 / the curve's maximum, by species (4 snag)
static const float3 OUTLINE[5] = { float3(0.2405, 0.558, 1.6300), float3(0.137, 0.745, 1.4635), float3(0.137, 0.745, 1.4635), float3(0.137, 0.745, 1.4635), float3(0.0, 0.7, 1.0) };
static const float TIP_SLOPE = 0.4; // near.rs
// near.rs ConiferSpecies::base, by species and variant
static const float4 CROWN_BASE[5] = { float4(0.42, 0.20, 0.08, 0.03), float4(0.30, 0.10, 0.04, 0.02), float4(0.30, 0.15, 0.06, 0.02), float4(0.26, 0.10, 0.04, 0.02), float4(0.26, 0.17, 0.11, 0.05) };
static const float LEAN[4] = { 0.0, 0.04, 0.09, 0.16 }; // crowns.rs
static const float DARK = 0.42; // crowns.rs

// Direction in eighths of a turn from east (the diamond angle, exact at the eight).
float crown_sector(float x, float y)
{
    float v = y / max(abs(x) + abs(y), 1e-4);
    return 2.0 * (x >= 0.0 ? (y >= 0.0 ? v : 4.0 + v) : 2.0 - v);
}

// Light left toward a direction, 0 to 1.
float crown_light(uint cr, float sector)
{
    uint i = uint(sector) & 7u;
    float f = sector - floor(sector);
    f = f * f * (3.0 - 2.0 * f);
    float a = float((cr >> (2u * i)) & 3u), b = float((cr >> (2u * ((i + 1u) & 7u))) & 3u);
    return (a + (b - a) * f) / 3.0;
}

// The live crown's own top over the height the tree stands at: above 1 where it broke off.
float crown_top(uint cr)
{
    uint top = (cr >> 16u) & 3u;
    float cut = float((cr >> 18u) & 7u) / 16.0;
    return top == 2u ? 1.0 / (1.0 - cut) : (top == 3u ? 1.0 - cut : 1.0);
}

// Height of the live crown's base over the tree's. `ragged`: unevenness by bough (mean 0.013).
float crown_foot(uint cr, uint kind, float light, float ragged)
{
    float rock = float(cr >> 31u);
    return (0.46 + (CROWN_BASE[kind][2] - 0.46) * light) * (1.0 - rock) + ragged * (1.0 - 0.6 * rock) - 0.04 * rock;
}

// Crown radius (m) at height z of a tree H tall and R wide on its open side.
float crown_width(uint cr, uint kind, float H, float R, float light, float foot, float z)
{
    uint top = (cr >> 16u) & 3u;
    float age = float((cr >> 29u) & 3u) / 3.0, P = crown_top(cr);
    float a = OUTLINE[kind][0], b = OUTLINE[kind][1] * (top == 1u ? 0.62 : 1.0) * (1.12 - 0.3 * age);
    float zz = clamp((z / H - foot) / (P - foot), 0.02, 1.0), zm = a / (a + b);
    float r = R * (DARK + (1.0 - DARK) * light) * pow(zz / zm, a) * pow((1.0 - zz) / (1.0 - zm), b);
    // how fast it widens under the tip: rounded tops at once, trees on rock each their own
    float tip = top == 1u ? 1.2 : ((cr >> 31u) != 0u ? 0.5 + 0.6 * float((cr * 0x9e3779b9u) >> 8u) / 16777216.0 : TIP_SLOPE);
    return min(r, tip * max(P * H - z, 0.0));
}

// The same of an unshaped crown of variant `form`.
float plain_width(uint kind, uint form, float H, float R, float z)
{
    float foot = CROWN_BASE[kind][form];
    float t = clamp((z / H - foot) / (1.0 - foot), 0.0, 1.0);
    return min(R * OUTLINE[kind][2] * pow(max(t, 0.02), OUTLINE[kind][0]) * pow(1.0 - t, OUTLINE[kind][1]), TIP_SLOPE * (1.0 - t) * H * (1.0 - foot));
}

// Near instances: where a point r from the stem at height z of an archetype (grown as an
// unshaped crown, Ha tall, Ra wide) belongs in a tree H tall and R wide. The stem keeps its girth.
float near_radius(uint cr, uint kind, uint form, float Ha, float Ra, float H, float R, float light, float z, float r)
{
    float own = plain_width(kind, form, Ha, Ra, z);
    float want = cr == 0u ? plain_width(kind, form, Ha, R, z) : crown_width(cr, kind, H, R, light, crown_foot(cr, kind, light, 0.013), z);
    // Inside `stem` nothing moves: the wood itself, also where no crown is left (a dead leader).
    float stem = min(0.02 * Ha, max(0.4 * min(own, want), 0.014 * max(Ha - z, 0.0) + 0.01));
    return r <= stem ? r : stem + (r - stem) * clamp((want - stem) / max(own - stem, 1e-3), 0.0, 4.0);
}

// Whether a crown has foliage at height z in a direction with this light.
bool crown_leafy(uint cr, uint kind, float H, float light, float z)
{
    return cr == 0u || (z >= H * crown_foot(cr, kind, light, 0.013) && z <= H * min(crown_top(cr), 1.0));
}
