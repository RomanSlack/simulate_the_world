// One field for where brush ends (docs/research/rivals-brush-2026-12-25.md). CPU twin: src/thicket.rs.
//
// Every reader of the thicket pattern asks the same question of a point: how far inside a thicket is it?
//   where brush grows: the cell's cover and the terrain shift (zt) with the 32 and 64 m octaves of the
//                      patch noise, as before;
//   where it ends:     clones of a 12 m lattice with additive weights, after shrubs-b2 (ADR 0167): cuts of
//                      about 100 m2, clones measured 110. Each has its own vigour hash. A clone the place
//                      supports pushes its border outward, one it does not support draws back;
//                      neighbours that both live close without a gap.
// The value is continuous in the point and in zt, needs no camera, and carries its own far form: borders
// soften with the footprint and clones under a pixel leave their expected share (ADR 0010).

static const int THICKET_CELL = 3072;          // 12 m in 2^-8 m units; src/thicket.rs CELL
static const float THICKET_EDGE_M = 1.6;       // src/thicket.rs EDGE_M: half width of a border
static const float THICKET_REACH = 2.5;        // src/thicket.rs REACH: deepest a point can be, in edges
static const float THICKET_GROWTH = 12.0;      // src/thicket.rs GROWTH: how fast a clone comes in with the share
static const float THICKET_COARSE = 0.35;      // src/thicket.rs COARSE: variance share of the two octaves
static const float THICKET_WEIGHT_M = 2.5;     // src/thicket.rs WEIGHT_M: largest additive weight

// x: depth in the units of patch_prob (noise_cdf(x) is the membership, 0 the border); yzw: its gradient per
// metre. zt: threshold of the place. foot: metres a pixel.
float4 thicket_field(LatticePoint3 lp, float foot, float zt)
{
    float y = 0.0, kept = 0.0;
    for (uint o = 4u; o < 6u; o++)
    {
        float mk = saturate((exp2(float(F.oct[o].w) - 8.0) / foot - 2.0) * 0.5);
        kept += 0.5 * mk * mk;
        if (mk > 0.0)
        {
            OctaveSeed3 os;
            os.s = F.oct[o].xyz;
            os.off = F.off[o].xyz;
            y += mk * gnoise3(lp, F.oct[o].w, os).x;
        }
    }
    float z = (sqrt(0.5 * THICKET_COARSE) * F.clump.y * y - zt) / sqrt(1.0 - THICKET_COARSE * kept);
    float hold = noise_cdf(z); // share of the ground that is thicket around here

    float lam = float(THICKET_CELL) / 256.0;
    float far = saturate((2.0 * lam / foot - 1.0) * 0.5); // a clone and the opening beside it are one wave
    if (far <= 0.0)
        return float4(z, 0.0, 0.0, 0.0);
    int3 r = lp.p % THICKET_CELL;
    r += int3(r.x < 0 ? THICKET_CELL : 0, r.y < 0 ? THICKET_CELL : 0, r.z < 0 ? THICKET_CELL : 0);
    int3 c = (lp.p - r) / THICKET_CELL;
    float3 q = (float3(r) + lp.sub) / 256.0;
    float reach = THICKET_REACH * THICKET_EDGE_M;
    // to the nearest thicket and to the nearest opening; a clone beyond the 27 cells is never nearer than
    // this bound, so leaving it out makes no seam
    float a = lam - THICKET_WEIGHT_M - reach, d = a;
    float3 ga = float3(0.0, 0.0, 0.0), gd = float3(0.0, 0.0, 0.0);
    for (int k = 0; k < 27; k++)
    {
        int3 o = int3(k % 3, (k / 3) % 3, k / 9) - int3(1, 1, 1);
        uint3 h = pcg3d(asuint(c + o) ^ F.crown_seed.yxz);
        uint3 g = pcg3d(h ^ F.crown_seed.xyz);
        float3 e = q - (float3(o) + float3(h >> 8u) * (1.0 / 16777216.0)) * lam;
        float l = length(e);
        float w = l - THICKET_WEIGHT_M * float(g.y >> 8u) * (1.0 / 16777216.0);
        float v = clamp(reach * THICKET_GROWTH * (hold - float(g.x >> 8u) * (1.0 / 16777216.0)), -reach, reach);
        if (w - v < a)
        {
            a = w - v;
            ga = e / max(l, 1e-3);
        }
        if (w + v < d)
        {
            d = w + v;
            gd = e / max(l, 1e-3);
        }
    }
    // what the footprint blurs of a border goes to the expected share, so the mean stays
    far *= THICKET_EDGE_M / sqrt(THICKET_EDGE_M * THICKET_EDGE_M + 0.0625 * foot * foot);
    float s = 0.5 / THICKET_EDGE_M;
    return float4(lerp(z, (d - a) * s, far), (gd - ga) * (s * far));
}
