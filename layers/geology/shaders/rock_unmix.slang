// stw-geology: the one rock unmixing rule (ADR 0025), included by every consumer of
// geology.rock (the app resolve, trees-conifer's stand) so they cannot drift apart.
//
//   rk     the geology.rock texel: x cover e, y cell fraction f, z (lithology | k code << 4) / 255, w valid
//   rho    terrain's albedo at the pixel (linear rgb, as measured: not topographically corrected)
//   ends   per lithology rock albedo end member (rgb, w 1 where measured): Geology::end_members
//
// The measured cell albedo is rho = f A_r / k + (1 - f) a_rest: the rock part as the satellites
// saw it on the slope (k: the interim topographic factor of bare quartzite, ADR 0025 decision 6,
// removed once terrain-0022 publishes corrected albedo), the rest uncorrected (canopies are not
// Lambertian; terrain-0022 corrects them per community). Solved for a_rest with f capped so the
// rest keeps at least 15% of rho in every channel. The cell mean of the result,
// f A_r + (1 - f) a_rest, is rho with only the rock part corrected (rule 4).

struct RockMix
{
    bool valid;      // the field has data and the lithology has an end member
    float e;         // effective rock cover of the pixel (0 where f = 0)
    float f;         // effective cell fraction
    uint lith;       // lithology id
    float3 a_rock;   // rock albedo (flat-equivalent)
    float3 a_rest;   // albedo of the rest of the cell (as measured)
    float3 albedo;   // the pixel's albedo: e a_rock + (1 - e) a_rest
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
    uint code = uint(rk.z * 255.0 + 0.5);
    uint lith = min(code & 15u, 8u);
    float4 ar = ends[lith];
    if (rk.w < 0.5 || ar.w < 0.5 || rk.y <= 0.0)
        return r; // no field, no end member, or no rock: e = f = 0, k = 1
    float k = ROCK_K_MIN + float(code >> 4u) * ((ROCK_K_MAX - ROCK_K_MIN) / 15.0);
    float3 rho_p = max(rho, 1e-4);
    float3 seen = ar.rgb / k; // rock as measured on this slope
    float3 lo = 0.15 * rho_p;
    float3 cap = select(seen > lo, 0.85 * rho_p / max(seen - lo, 1e-6), float3(1.0, 1.0, 1.0));
    float f = min(min(rk.y, 0.97), min(cap.x, min(cap.y, cap.z)));
    r.valid = true;
    r.lith = lith;
    r.f = f;
    r.e = saturate(rk.x * f / rk.y);
    r.a_rock = ar.rgb;
    r.a_rest = max(rho_p - f * seen, 0.0) / (1.0 - f);
    r.albedo = r.e * r.a_rock + (1.0 - r.e) * r.a_rest;
    return r;
}
