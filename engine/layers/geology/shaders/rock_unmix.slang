// stw-geology: the one rock unmixing rule (ADR 0025), included by every consumer of
// geology.rock (the app resolve, trees-conifer's stand) so they cannot drift apart.
//
//   rk     the geology.rock texel: x cover e, y cell fraction f, z (lithology | k code << 4 |
//          rest class << 7) / 255, w: 0 no field, 1 field without measured cover, below 1
//          measured lidar tree cover c as (1 + round(253 c)) / 255 (ADR 0025 decision 7). Rest class 1 (stand on rock): bedrock on the cliff
//          band, where the non-rock part is conifer crowns over rock ground; 0: ground (soil,
//          grass, shrub).
//   rho    terrain's albedo at the pixel (linear rgb; the v4-june field is C-corrected, so the
//          field's k code is 1 everywhere)
//   ends   per lithology rock albedo end member (rgb, w 1 where measured): Geology::end_members;
//          slot 0 (lithology "none", no rock) holds the conifer canopy end member of rest class 1
//
// The measured cell albedo is rho = f A_r / k + (1 - f) a_rest: the rock part as the satellites
// saw it on the slope (k: the interim topographic factor of bare quartzite, ADR 0025 decision 6,
// removed once terrain-0022 publishes corrected albedo), the rest uncorrected (canopies are not
// Lambertian; terrain-0022 corrects them per community). Solved for a_rest, with the
// rest held within [0.5, 1.5] x rho per channel (see below). Where the rest does not clamp, the
// cell mean of the result, f A_r + (1 - f) a_rest, is rho with only the rock part corrected (rule 4).
//
// Rest class 1 (stand on rock): the field's f is the rock share of the sunlit part from mixture
// analysis with a shade member, so the rest is the conifer canopy end member A_c (crowns, their
// shadows and gaps, as dense forest is seen). The end members set only the split: A_r and A_c are
// scaled together so the cell mean f A_r + (1 - f) A_c equals rho in luminance (rule 4,
// trees-conifer-0032). No tree-shadow factor: the lidar CHM gives the overpass-to-view canopy
// shadow ratio on vv014's face as 1.00 (trees-conifer tools/overpass_shadow.py), so the old
// "rho without the overpass's tree shadows" (about 1.15x) is gone.

struct RockMix
{
    bool valid;      // the field has data and the lithology has an end member
    float e;         // effective rock cover of the pixel (0 where f = 0)
    float f;         // effective cell fraction
    uint lith;       // lithology id
    float3 a_rock;   // rock albedo (flat-equivalent)
    float3 a_rest;   // albedo of the rest of the cell (as measured)
    float3 albedo;   // the pixel's albedo: e a_rock + (1 - e) a_rest
    bool stand_on_rock; // rest class 1: a_rest is conifer canopy (crowns, shadows, gaps), its gaps rock
    float3 gap;      // ground between the crowns where stand_on_rock (a_rock), else a_rest
    bool cover_measured; // lidar measured the cell's tree cover (decision 7)
    float cover;     // that cover (map view, share of the cell above 3 m), 0 where not measured
};

static const float ROCK_K_MIN = 0.76;
static const float ROCK_K_MAX = 1.96;

RockMix rock_unmix(float4 rk, float3 rho, float4 ends[9])
{
    RockMix r;
    r.valid = false;
    r.e = 0.0;
    r.f = 0.0;
    r.lith = 0u;
    r.a_rock = rho;
    r.a_rest = rho;
    r.albedo = rho;
    r.stand_on_rock = false;
    r.gap = rho;
    r.cover_measured = rk.w > 0.0 && rk.w < 0.999;
    r.cover = r.cover_measured ? saturate((rk.w * 255.0 - 1.0) / 253.0) : 0.0;
    uint code = uint(rk.z * 255.0 + 0.5);
    uint lith = min(code & 15u, 8u);
    float4 ar = ends[lith];
    if (rk.w <= 0.0 || lith == 0u || ar.w < 0.5 || rk.y <= 0.0)
        return r; // no field, no end member, or no rock: e = f = 0, k = 1
    float k = ROCK_K_MIN + float((code >> 4u) & 7u) * ((ROCK_K_MAX - ROCK_K_MIN) / 15.0);
    float3 rho_p = max(rho, 1e-4);
    float3 seen = ar.rgb / k; // rock as measured on this slope
    // f is the field's, never capped by the pixel's albedo: terrain's albedo steps on its 30 m
    // texels, and a per-pixel cap printed those steps into the rock cover (west-face stand,
    // 2026-12-12). The rest is the residual, held within [0.5, 1.5] x rho per channel so the
    // 1 / (1 - f) of the residual cannot blow texel differences up into saturated colour; where
    // it clamps, the pixel mean departs from rho (the field's f disagrees with that texel).
    float f = min(rk.y, 0.97);
    r.valid = true;
    r.lith = lith;
    r.f = f;
    r.e = saturate(rk.x * f / rk.y);
    r.a_rock = ar.rgb;
    // ADR 0104: the residual is taken in luminance and keeps the pixel's own hue. Solved per channel,
    // each one clamped on its own, a small mismatch of the rock's end member turned into neon green,
    // orange and purple ground around every outcrop.
    float3 Yl = float3(0.2126, 0.7152, 0.0722);
    float y_rho = dot(rho_p, Yl);
    r.a_rest = rho_p * clamp((y_rho - f * dot(seen, Yl)) / ((1.0 - f) * y_rho), 0.6, 1.2);
    // The end member is the p95, clean lit faces: unpinned it drew rock 1.23x the photo (below).
    // Class 1 pins it to the cell; rock among brush and soil is stained and broken, so 1 / 1.23.
    r.a_rock = ar.rgb * 0.81;
    r.stand_on_rock = (code & 128u) != 0u && ends[0].w > 0.5;
    if (r.stand_on_rock)
    {
        r.f = min(rk.y, 0.97);
        r.e = saturate(rk.x * r.f / rk.y);
        r.a_rest = ends[0].rgb;
        // trees-conifer-0032: the cell mean pinned to rho in luminance (header). Unpinned, the p95
        // A_r carried straight to the screen: rock class 1.23x the photo at vv001 and 1.16x at
        // vv009, pinned 0.97x and 0.99x (bench/mountains/class_gaps.py).
        float3 Yw = float3(0.2126, 0.7152, 0.0722);
        float m = dot(r.f * ar.rgb + (1.0 - r.f) * r.a_rest, Yw);
        float s = clamp(dot(rho_p, Yw) / max(m, 1e-4), 0.25, 4.0);
        // ADR 0093: the rock keeps most of its own reflectance. The 30 m albedo under it carries
        // the shadows and trees of its overpass, and where terrain's shade and terrain.normal
        // disagree on a wall, rho ran up to 4x and drew blue-white streaks.
        r.a_rock = ar.rgb * clamp(sqrt(s), 0.8, 1.25);
        r.a_rest = r.a_rest * clamp(s, 0.25, 2.0);
    }
    r.albedo = r.e * r.a_rock + (1.0 - r.e) * r.a_rest;
    r.gap = r.stand_on_rock ? r.a_rock : r.a_rest;
    return r;
}
