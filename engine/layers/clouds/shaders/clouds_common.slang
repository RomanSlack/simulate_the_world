// Include-only. Cloud density math shared by the two data backends (clouds-0005, -0006):
//   clouds.slang      storage buffers, manual interpolation (parity reference, tests)
//   cloud_field.slang hardware-filtered textures (the render passes)
// Same function as layers/clouds/src/density.rs (f64 reference); parameter packing in
// src/gpu.rs. A backend defines, before or after including this file (Slang resolves
// functions module-wide):
//   float cl_sample(uint ch, float3 y)   trilinear noise sample, decoded to zero-mean noise
//
// Bindings (set CLOUDS_SET, default 0): 0 params (uint), 2 tables (float). Backends add
// 1 (noise volume) and 3 (snapshot columns).

#ifndef CLOUDS_SET
#define CLOUDS_SET 0
#endif

#ifdef CL_PARAMS_UNIFORM
// clouds-0011: the texture backend reads the parameters from a uniform buffer. Every sample
// reads 15 words per noise octave at addresses that are the same for the whole dispatch;
// from a storage buffer each one was a per-thread memory load. CL_PARAM_VEC4 = PARAM_WORDS
// rounded up to whole uint4 (gpu.rs PARAM_VEC4, checked by a test).
static const uint CL_PARAM_VEC4 = 177u;
struct ClParamBlock
{
    uint4 v[CL_PARAM_VEC4];
};
[[vk::binding(0, CLOUDS_SET)]] ConstantBuffer<ClParamBlock> cl_params;
uint cl_word(uint i) { return cl_params.v[i >> 2u][i & 3u]; }
#else
[[vk::binding(0, CLOUDS_SET)]] StructuredBuffer<uint> cl_params;
uint cl_word(uint i) { return cl_params[i]; }
#endif
[[vk::binding(2, CLOUDS_SET)]] StructuredBuffer<float> cl_tables;

static const uint CL_VOL_N = 128u;
static const uint CL_CDF_N = 1024u;
static const uint CL_TABLE_CDF = 8u;
static const uint CL_TABLE_INV = 8u + 5u * 1024u;
static const uint CL_OCT = 32u;
static const uint CL_OCT_WORDS = 15u;
static const uint CL_NODE = 31u;
static const uint CL_LAYER_FIELDS = 10u;
static const float CL_Q_SCALE = 106.0;
static const float CL_R_COV = 6371000.0;
static const float CL_PROFILE_BASE = 0.1;
static const float CL_PROFILE_TOP = 0.5;
static const float CL_PROFILE_INTEGRAL = 0.7;
static const float CL_NU = 0.05;
// WGS84
static const float CL_A = 6378137.0;
static const float CL_B = 6356752.314245;
static const float CL_E2 = 0.00669437999014;
static const float CL_EP2 = 0.00673949674228;

// Wavelengths: cover 8000 m / 2^k (k < 4), erosion 800 m / 2^j (j < 3), billow 1600 m / 2^j
// (j < 8), computed in the loops (noise.rs COVER_LAMBDA_M, EROSION_LAMBDA_M, CU_BILLOW_LAMBDA_M).
// clouds-0012 cumulus shape (density.rs CU_*, noise.rs CU_BILLOW_*).
static const float CL_CU_GRAD = 3.4e-4;
static const float CL_CU_S0 = 1600.0;
static const float CL_CU_ASPECT = 1.0;
// clouds-0015 (density.rs CU_TOP_*): soft per-cloud cap plus vertical billows on the top.
static const float CL_CU_TOP_MIN = 0.6;
static const float CL_CU_TOP_MAX = 0.85;
static const float CL_CU_TOP_GROW = 2000.0;
static const float CL_CU_TOP_BILLOW = 0.6;
static const float CL_CU_TOP_FINE = 0.3;
static const float CL_CU_TOP_LIFT_IN = 150.0;
static const float CL_CU_BASE_ROUND = 120.0;
static const float CL_CU_LWC1 = 0.6e-3;
static const float CL_CU_BILLOW_AMP = 0.2;

struct CloudSample
{
    float sigma_t;
    float ice_fraction;
};

// One layer of a snapshot column, interpolated at a point and reduced to what the density
// needs per sample (cl_layer_from_fields).
struct ClLayer
{
    float c0;      // cover_lod0
    float cc;      // cover
    float2 off;    // threshold offsets, state 1 and states 2 to 4
    float z0;      // base, m above the ellipsoid
    float z1;      // top
    float sigma_l; // extinction of a fully cloudy column at profile 1 (0: layer empty)
    float icef;    // ice fraction
    float3 shear;  // wind change across deck, or relative to middle for ice (ECEF m/s)
    float3 d;      // advection displacement (m, ECEF), wind x time since the snapshot
    float cu;      // clouds-0012: cumulus weight before the footprint fade (0: stratiform)
    float sig1;    // clouds-0012: cumulus extinction 1 km above the base (1/m)
    float tau;     // clouds-0012: column optical depth (high-layer sheets)
};

float cl_pf(uint i) { return asfloat(cl_word(i)); }
float3 cl_pf3(uint i) { return float3(cl_pf(i), cl_pf(i + 1u), cl_pf(i + 2u)); }

// Octave o (word base b): y = red + R d * inv_period, d = position minus the anchor's.
float cl_octave(uint b, float3 d)
{
    float3 r0 = cl_pf3(b);
    float3 r1 = cl_pf3(b + 3u);
    float3 r2 = cl_pf3(b + 6u);
    float ip = cl_pf(b + 9u);
    float3 y = cl_pf3(b + 10u) + float3(dot(r0, d), dot(r1, d), dot(r2, d)) * ip;
    return cl_pf(b + 13u) * cl_sample(cl_word(b + 14u), y);
}

float cl_weight(float lambda, float fp)
{
    if (fp <= 0.0) return 1.0;
    return clamp(log2(lambda / (2.0 * fp)), 0.0, 1.0);
}

float cl_cdf(uint s, float x)
{
    float r = cl_tables[s];
    float t = (x + r) / (2.0 * r) * float(CL_CDF_N - 1u);
    if (t <= 0.0) return 0.0;
    if (t >= float(CL_CDF_N - 1u)) return 1.0;
    uint i = uint(floor(t));
    float f = t - float(i);
    uint b = CL_TABLE_CDF + s * CL_CDF_N + i;
    return lerp(cl_tables[b], cl_tables[b + 1u], f);
}

float cl_inv_cdf(float u)
{
    float t = clamp(u, 0.0, 1.0) * float(CL_CDF_N - 1u);
    uint i = min(uint(floor(t)), CL_CDF_N - 2u);
    float f = t - float(i);
    return lerp(cl_tables[CL_TABLE_INV + i], cl_tables[CL_TABLE_INV + i + 1u], f);
}

// Coverage probability of layer l (noise.rs CloudNoise::coverage).
float cl_coverage(uint l, float3 dcov, float fc0, float fc, float2 off, float fp)
{
    // clouds-0011: no local arrays here (naga spills a runtime-indexed local array to memory
    // and zero-initialises it at kernel entry; with every call site inlined that was most of
    // the march's cost). Wavelengths are 8000 m / 2^k, exact in f32.
    uint s = 0u;
    bool counting = true;
    for (uint k = 0u; k < 4u; k++)
    {
        float wk = cl_weight(8000.0 / float(1u << k), fp);
        if (counting && wk >= 1.0) s++; else counting = false;
    }
    float w0 = cl_weight(8000.0, fp);
    if (s == 0u && w0 <= 0.0) return clamp(fc0, 0.0, 1.0);
    if (fc <= 0.0 && fc0 <= 0.0) return 0.0;
    if (fc >= 1.0 && fc0 >= 1.0) return 1.0;
    // Per-state threshold: off.x at state 1, off.y at states 2 to 4.
    float thr0 = fc <= 0.0 ? 1e30 : (fc >= 1.0 ? -1e30 : cl_inv_cdf(1.0 - fc));
    bool open = fc > 0.0 && fc < 1.0;
    float partial = 0.0;
    uint base = CL_OCT + l * 4u * CL_OCT_WORDS;
    for (uint k = 0u; k < s; k++)
        partial += cl_octave(base + k * CL_OCT_WORDS, dcov);
    float thr_s = thr0 + (open ? (s <= 1u ? off.x : off.y) : 0.0);
    float p_s = s == 0u ? clamp(fc0, 0.0, 1.0) : 1.0 - cl_cdf(s, thr_s - partial);
    float ws = s < 4u ? cl_weight(8000.0 / float(1u << s), fp) : 0.0;
    if (s == 4u || ws <= 0.0) return p_s;
    float next = partial + cl_octave(base + s * CL_OCT_WORDS, dcov);
    float thr_s1 = thr0 + (open ? (s + 1u <= 1u ? off.x : off.y) : 0.0);
    float p_s1 = 1.0 - cl_cdf(s + 1u, thr_s1 - next);
    return p_s + (p_s1 - p_s) * ws;
}

float cl_erosion(uint l, float3 d, float fp)
{
    float m = 1.0;
    uint base = CL_OCT + 12u * CL_OCT_WORDS + l * 3u * CL_OCT_WORDS;
    for (uint j = 0u; j < 3u; j++)
    {
        float w = cl_weight(800.0 / float(1u << j), fp);
        if (w > 0.0) m += w * cl_octave(base + j * CL_OCT_WORDS, d);
    }
    return m;
}

float cl_smoothstep(float a, float b, float x)
{
    float t = clamp((x - a) / (b - a), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

float cl_profile(float hn)
{
    if (hn < 0.0 || hn > 1.0) return 0.0;
    return cl_smoothstep(0.0, CL_PROFILE_BASE, hn) * (1.0 - cl_smoothstep(CL_PROFILE_TOP, 1.0, hn));
}

// Layer state from its 10 interpolated fields (cover_lod0, cover, offset1, offset2, base,
// top, water path, ice, wind_u, wind_v), the droplet radii, local east and north and the
// time since the snapshot.
ClLayer cl_layer_from_fields(float v[10], float r_liq, float r_ice, float3 e, float3 nn, float dt, uint l, float land, inout float3 wind_below)
{
    ClLayer L;
    L.tau = 0.0;
    // params word 27: CloudParams::fine_shapes (0 or 1)
    // The baked path also reads L.cu when estimating ice fraction.
    float convective = cl_smoothstep(0.3, 0.6, land) * (1.0 - cl_smoothstep(0.6, 0.9, v[1]));
    L.cu = cl_pf(27u) * (l >= 2u ? 1.0 : convective * (1.0 - cl_smoothstep(0.08, 0.32, v[7])));
    L.sig1 = 1.5 * CL_CU_LWC1 / (1000.0 * r_liq);
    L.c0 = v[0];
    L.cc = v[1];
    L.off = float2(v[2], v[3]);
    L.z0 = v[4];
    L.z1 = v[5];
    L.icef = v[7];
    float3 wind = e * v[8] + nn * v[9];
    L.shear = l == 0u ? float3(0.0) : wind - wind_below;
    wind_below = wind;
    L.d = wind * dt;
    L.sigma_l = 0.0;
    if ((L.cc <= 0.0 && L.c0 <= 0.0) || L.z1 <= L.z0) return L;
    float w = v[6] * 1e-3;
    float tau = 1.5 * w * ((1.0 - L.icef) / (1000.0 * r_liq) + L.icef / (917.0 * r_ice));
    if (tau <= 0.0) return L;
    L.sigma_l = tau / ((L.z1 - L.z0) * CL_PROFILE_INTEGRAL);
    L.tau = tau;
    return L;
}

// Estimate shear from the two layer centres. Never extrapolate beyond
// the measured difference when the layers overlap or are out of order.
void cl_deck_shear(inout ClLayer low, inout ClLayer mid)
{
    float dz = 0.5 * ((mid.z0 - low.z0) + (mid.z1 - low.z1));
    float3 dv = low.z1 > low.z0 && mid.z1 > mid.z0 && dz > 0.0 ? mid.shear : float3(0.0);
    low.shear = dv * saturate((low.z1 - low.z0) / max(dz, 1.0));
    mid.shear = dv * saturate((mid.z1 - mid.z0) / max(dz, 1.0));
}

// clouds-0012: octave sample without its amplitude.
float cl_octave_raw(uint b, float3 d)
{
    float3 r0 = cl_pf3(b);
    float3 r1 = cl_pf3(b + 3u);
    float3 r2 = cl_pf3(b + 6u);
    float ip = cl_pf(b + 9u);
    float3 y = cl_pf3(b + 10u) + float3(dot(r0, d), dot(r1, d), dot(r2, d)) * ip;
    return cl_sample(cl_word(b + 14u), y);
}

// Resolved coverage excess (noise.rs coverage_excess): all four octaves minus the threshold.
// ADR 0111: below `floor_` the caller sees no cloud whatever the exact value, so the finer
// octaves are fetched only while they could still lift the sum above it (|decoded texel| is at
// most CL_N_MAX). Same sum in the same order where the value matters.
// Metres around the last density sample that are certain to be clear too, within the heights of
// the layers it was in (0: not known). The excess changes by at most CL_COV_SLOPE[k] a metre
// for octave k: amplitude x the steepest texel step of the noise volume (noise.rs, tested).
static float cl_clear_m;
static const float4 CL_COV_SLOPE = float4(4.7e-4, 5.4e-4, 6.6e-4, 8.0e-4);
static const float CL_N_MAX = 1.208; // noise.rs N_MAX = 128 / 106, rounded up
float cl_cover_excess(uint l, float3 dcov, float fc, float2 off, float floor_)
{
    if (fc <= 0.0) return -1e9;
    if (fc >= 1.0) { cl_clear_m = 0.0; return 1e9; }
    uint base = CL_OCT + l * 4u * CL_OCT_WORDS;
    float thr = cl_inv_cdf(1.0 - fc) + off.y;
    float a2 = cl_pf(base + 2u * CL_OCT_WORDS + 13u) * CL_N_MAX;
    float a3 = cl_pf(base + 3u * CL_OCT_WORDS + 13u) * CL_N_MAX;
    float a1 = cl_pf(base + CL_OCT_WORDS + 13u) * CL_N_MAX;
    float partial = cl_octave(base, dcov);
    float need = thr + floor_ - 1e-3;
    float gap = need - (partial + a1 + a2 + a3);
    float slope = CL_COV_SLOPE.x;
    if (gap > 0.0) { cl_clear_m = min(cl_clear_m, gap / slope); return -1e9; }
    partial += cl_octave(base + CL_OCT_WORDS, dcov);
    gap = need - (partial + a2 + a3);
    slope += CL_COV_SLOPE.y;
    if (gap > 0.0) { cl_clear_m = min(cl_clear_m, gap / slope); return -1e9; }
    partial += cl_octave(base + 2u * CL_OCT_WORDS, dcov);
    gap = need - (partial + a3);
    slope += CL_COV_SLOPE.z;
    if (gap > 0.0) { cl_clear_m = min(cl_clear_m, gap / slope); return -1e9; }
    partial += cl_octave(base + 3u * CL_OCT_WORDS, dcov);
    cl_clear_m = min(cl_clear_m, max(need - partial, 0.0) / (slope + CL_COV_SLOPE.w));
    return partial - thr;
}

// Billow displacement in metres (noise.rs billow).
// `stop`: the caller sees no cloud at or below this displacement, so the sum ends once the octaves
// left (at most 0.8 x amplitude each, the fine ones at the deck's 0.55) cannot lift it above.
float cl_billow(uint l, float3 d, float fp, float stop, out float coarse)
{
    coarse = 0.0;
    // Billow octaves follow the 12 cover and 9 erosion octaves (gpu.rs param_words).
    uint base = CL_OCT + 21u * CL_OCT_WORDS + l * 8u * CL_OCT_WORDS;
    float acc = 0.0;
    float rest = 654.0;
    for (uint j = 0u; j < 8u && acc + rest > stop; j++)
    {
        float lam = 1600.0 / float(1u << j);
        float w = cl_weight(lam, fp);
        float n = w > 0.0 ? cl_octave_raw(base + j * CL_OCT_WORDS, d) : 0.0;
        float v = w * CL_CU_BILLOW_AMP * lam * pow(1600.0 / lam, 0.3) * (0.8 - abs(n) / 0.3);
        acc += v;
        if (lam >= 200.0) coarse += v;
        rest = j == 0u ? 361.0 : (j == 1u ? 204.0 : (j == 2u ? 107.0 : 1e9));
    }
    return acc;
}

// density.rs cumulus_sigma.
float cl_cumulus_sigma(float e, float billow_m, float billow_coarse, float hz, float thick, float fp, float sig1)
{
    // Inward billow pushes reach at most half the coverage depth plus 60 m (no tunnels).
    float s0 = e / CL_CU_GRAD;
    float s = s0 + max(billow_m, -(0.5 * max(s0, 0.0) + 60.0)) * (0.35 + 0.65 * cl_smoothstep(0.0, 400.0, hz));
    if (s <= 0.0) return 0.0;
    // sqrt softened at the edge (slope at most 0.5 sqrt(S0 / 25 m) = 4): f32 rounding of s near 0
    // must not flip the 8 m edge ramp (CPU parity).
    float dome = CL_CU_ASPECT * (sqrt((s + 25.0) * CL_CU_S0) - sqrt(25.0 * CL_CU_S0));
    float cap = thick * (CL_CU_TOP_MIN + (CL_CU_TOP_MAX - CL_CU_TOP_MIN) * cl_smoothstep(0.0, CL_CU_TOP_GROW, s0));
    // power-4 smooth min, scaled by cap so dome^4 stays inside f32 range
    float dq = dome / cap;
    float top0 = dome / sqrt(sqrt(dq * dq * dq * dq + 1.0));
    float wv = cl_smoothstep(0.3, 0.9, hz / max(top0, 1.0));
    float bv = billow_coarse + CL_CU_TOP_FINE * (billow_m - billow_coarse);
    // Lift only inside the macro outline (density.rs): edge lifts pinched off spiky islands.
    if (bv > 0.0) bv *= cl_smoothstep(0.0, CL_CU_TOP_LIFT_IN, s0);
    float top = min(top0 + CL_CU_TOP_BILLOW * wv * max(bv, -0.4 * top0), thick);
    // Use the same filtered billows as the side wall. Entrained air
    // lifts the margin between lobes. Limit erosion in shallow columns.
    float lift = cl_smoothstep(-510.0, 650.0, -billow_coarse - 2.6 * (billow_m - billow_coarse));
    float base = 0.5 * max(CL_CU_BASE_ROUND - s, 0.0) + min(460.0, 0.42 * top0) * lift;
    float m = min(top - hz, hz - base);
    float edge = cl_smoothstep(0.0, max(1.5 * fp, 8.0), m);
    if (edge <= 0.0) return 0.0;
    return sig1 * pow(max(hz - base, 20.0) / 1000.0, 2.0 / 3.0) * edge;
}

// density.rs sheet_sigma (high layer).
float cl_sheet_sigma(float e, float lift_m, float h, float z0, float z1, float fp, float tau)
{
    float hh = 0.5 * min(z1 - z0, 2000.0);
    float half_t = min(0.84 * hh, 250.0 + 0.56 * hh * cl_smoothstep(0.0, 0.8, e));
    float center = z0 + hh + clamp(lift_m, half_t - hh, hh - half_t);
    float ramp = min(max(100.0, 1.5 * fp), half_t);
    float mask = cl_smoothstep(-CL_NU, CL_NU, e);
    return tau * mask * cl_smoothstep(0.0, ramp, half_t - abs(h - center)) / (2.0 * half_t - ramp);
}

// Extinction of layer l at height h, offset o from the anchor, column offset dcov_geom
// (early returns instead of `continue` in the caller's loop: with `continue`, the
// Slang -> SPIR-V -> naga chain produced a loop that never advanced and hung the GPU;
// which step mistranslates it is not yet isolated). `icef_l`: ice fraction of the result
// (the cumulus part is liquid, clouds-0012).
float cl_layer_sigma(ClLayer L, uint l, float h, float3 o, float3 dcov_geom, float fp, out float icef_l)
{
    icef_l = 0.0;
    if (L.sigma_l <= 0.0) return 0.0;
    if (l == 2u && L.cu > 0.0)
    {
        // The sheets up close are at most 2 km deep. Without the same bound the unresolved
        // form fills the whole ice layer (often 4 to 8 km) and stands as walls on the
        // horizon. Wider footprints keep a depth their march steps can find.
        float deep = L.z1 - L.z0;
        float d = min(deep, max(2000.0, 2.0 * fp));
        L.z1 = L.z0 + d;
        L.sigma_l *= deep / d;
    }
    float hn = (h - L.z0) / (L.z1 - L.z0);
    float prof = cl_profile(hn);
    if (prof <= 0.0) { cl_clear_m = 0.0; return 0.0; }
    // Mixed-phase decks retain the column water path and ice fraction.
    // Blend out before coverage octaves alias, including on the sun ray.
    // Losing billow detail must not turn mixed-phase decks into liquid cumulus.
    float cold = l < 2u ? cl_pf(27u) * cl_weight(500.0, fp) * cl_smoothstep(0.08, 0.32, L.icef) : 0.0;
    float wcu = L.cu * cl_weight(1000.0, fp);
    // Keep the broad ice tilt while the coverage octaves resolve.
    // Only the small bend disappears with the detailed sheet.
    float bend = 0.0;
    float3 shift = L.d;
    if (l == 2u && L.cu > 0.0 && fp < 4000.0)
    {
        float z = saturate((h - L.z0) / min(L.z1 - L.z0, 2000.0)) - 0.5;
        float3 travel = L.shear * (3000.0 * z);
        float3 drift = travel * rsqrt(1.0 + 24.0 * z * z + dot(travel, travel) / (3800.0 * 3800.0));
        shift += drift;
        if (wcu > 0.0)
        {
            uint oct = CL_OCT + (21u + l * 8u) * CL_OCT_WORDS;
            bend = cl_octave_raw(oct, o - L.d);
            shift += 0.32 * wcu * bend * cross(normalize(cl_pf3(0u) + o), drift);
        }
    }
    float strat = 0.0;
    // The ice sheet leans kilometres with height, the plain stratiform cover has no bound.
    if (l == 2u || (wcu < 1.0 && cold < 1.0)) cl_clear_m = 0.0;
    if (wcu < 1.0 && cold < 1.0)
    {
        float cov = cl_coverage(l, dcov_geom - shift, L.c0 * prof, L.cc * prof, L.off, fp);
        if (cov > 0.0) strat = L.sigma_l * cov * cl_erosion(l, o - shift, fp);
    }
    if (cold > 0.0)
    {
        // Keep the large-scale tilt finite. Advect the two detail fields
        // at quarter and three-quarter height so each keeps its bandwidth.
        float3 adv = L.d + L.shear * (l == 0u ? 0.0 : 90.0 * (hn - 0.5));
        float3 slip = L.shear * (0.25 * cl_pf(15u));
        // The field slides by 90 s of shear over the layer's depth.
        float known = cl_clear_m;
        cl_clear_m = 1e9;
        float ex = cl_cover_excess(l, dcov_geom - adv, L.cc, L.off, -0.75);
        cl_clear_m = min(known, cl_clear_m / (1.0 + 90.0 * length(L.shear) / (L.z1 - L.z0)));
        // Erosion moves the edge by at most 0.58: no cloud below -0.75 (ADR 0111).
        if (ex <= -0.75) strat *= 1.0 - cold;
        else
        {
            float b = cl_erosion(l, o - adv + slip, fp) - 1.0;
            float mask = cl_smoothstep(-0.12, 0.12, ex + 0.6 * b);
            float deck = 0.0;
            if (mask > 0.0) // no cloud: skip the eight billow fetches (ADR 0111)
            {
                // A local, wind-sheared cloud top inside the sounding's upper bound.
                // Compress the profile and compensate the shorter optical path.
                float coarse;
                float depth = cl_smoothstep(0.08, 1.18, ex);
                float thick = max(L.z1 - L.z0, 1200.0);
                // Displacement below which `cap` lies under this height.
                float stop = hn >= 0.38 ? thick * (hn - 0.49 - 0.38 * depth) / (0.64 + 0.79 * depth) : -1e9;
                float billow = cl_billow(l, o - adv - slip, fp, stop, coarse);
                float relief = (coarse + 0.55 * (billow - coarse)) / thick;
                float cap = clamp(0.49 + 0.38 * depth + (0.64 + 0.79 * depth) * relief, 0.38, 1.0);
                // Thick cores condense lower. Filtered 3D billows leave ragged shreds
                // below the main deck. Bound the base so the two ramps cannot overlap.
                float base = clamp(0.16 * (1.0 - depth) - 0.55 * relief - 0.20 * b, 0.0, min(0.22, cap - 0.235));
                float rim = cl_smoothstep(base, base + 0.15, hn) * (1.0 - cl_smoothstep(cap - 0.085, cap, hn));
                float gain = CL_PROFILE_INTEGRAL / (cap - base - 0.1175);
                deck = L.sigma_l * mask * rim * gain * max(0.05, 1.0 + 2.0 * b);
            }
            strat = lerp(strat, deck, cold);
        }
    }
    float cu = 0.0;
    if (wcu > 0.0)
    {
        float ex = cl_cover_excess(l, dcov_geom - shift, L.cc, L.off, l == 2u ? -0.12 : -0.25);
        if (l == 2u)
        {
            cu = cl_sheet_sigma(ex, 400.0 * bend, h, L.z0, L.z1, fp, L.tau);
            if (cu > 0.0)
            {
                // Project the shear onto a common plane. The three filtered
                // erosion taps replace eight isotropic billow octaves.
                float center = L.z0 + 0.5 * min(L.z1 - L.z0, 2000.0);
                float3 air = o - shift - normalize(cl_pf3(0u) + o) * (h - center);
                float streak = cl_erosion(l, air, fp) - 1.0;
                cu *= clamp(1.0 + 5.0 * streak, 0.03, 1.97);
            }
        }
        else if (ex > -0.25)
        {
            // Below the largest billow push (652 m = 0.222 in e).
            float bc;
            float b = cl_billow(l, o - shift, fp, -1e9, bc);
            cu = cl_cumulus_sigma(ex, b, bc, h - L.z0, L.z1 - L.z0, fp, L.sig1);
        }
    }
    float vs = strat * (1.0 - wcu);
    float v = vs + cu * wcu;
    float vi = vs + (l == 2u ? cu * wcu : 0.0);
    icef_l = v > 0.0 ? vi * L.icef / v : 0.0;
    return v;
}

// Height above the WGS84 ellipsoid of the point at offset o from the anchor a, from the
// ellipsoid's own quadric (audit-sky). With M = diag(1/A^2, 1/A^2, 1/B^2), Q = p.M.p - 1 and
// s = sqrt(1 + Q), p / s lies on the ellipsoid and h = (s - 1) s / |M p| to within a
// millimetre below 20 km. Q is expanded about the anchor (its own Q comes from f64), so
// nothing cancels near the camera. A sphere fitted at the anchor was off by 0.1 km at
// 1,400 km of arc and by 13 km near the disc edge seen from 10,000 km.
static const float CL_WGS84_A = 6378137.0;
static const float3 CL_WGS84_M = float3(1.0, 1.0, 1.00673949674); // (1, 1, (A/B)^2)

// h from Q and m2 = A^2 |M p|^2.
float cl_quadric_h(float q, float m2)
{
    return CL_WGS84_A * q * sqrt((1.0 + q) / m2) / (1.0 + sqrt(1.0 + q));
}

float cl_height(float3 o)
{
    float3 a = cl_pf3(0u) / CL_WGS84_A;
    float3 d = o / CL_WGS84_A;
    float3 md = d * CL_WGS84_M;
    float3 mp = a * CL_WGS84_M + md;
    return cl_quadric_h(cl_pf(12u) + 2.0 * dot(a, md) + dot(d, md), dot(mp, mp));
}

// Column-point offset from the anchor's: R_COV (p/|p| - a/|a|), cancellation free.
float3 cl_dcov(float3 o)
{
    float3 a = cl_pf3(0u);
    float3 p = a + o;
    float oo = dot(o, o);
    float la = length(a);
    float lp = length(p);
    float dl = (2.0 * dot(a, o) + oo) / (lp + la);
    return CL_R_COV * (o / lp - a * (dl / (lp * la)));
}

// Geodetic latitude and longitude (radians, Bowring) of the point at offset o.
float2 cl_lat_lon(float3 o)
{
    float3 p = cl_pf3(0u) + o;
    float pr = sqrt(p.x * p.x + p.y * p.y);
    float th = atan2(p.z * CL_A, pr * CL_B);
    float st = sin(th);
    float ct = cos(th);
    float lat = atan2(p.z + CL_EP2 * CL_B * st * st * st, pr - CL_E2 * CL_A * ct * ct * ct);
    return float2(lat, atan2(p.y, p.x));
}
