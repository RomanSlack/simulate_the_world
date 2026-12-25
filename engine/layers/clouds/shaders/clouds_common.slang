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
static const uint CL_PARAM_VEC4 = 205u;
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
static const uint CL_TABLE_INV_CU = 8u + 6u * 1024u;
static const uint CL_TABLE_INV_GROUP = 8u + 7u * 1024u;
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
static const float CL_CU_S0 = 1200.0;
// Cumulus coverage (noise.rs CU_GATE), and the dome of a cloud with a thin body (density.rs).
static const float2 CL_CU_GATE = float2(-0.06, 0.12);
static const float CL_CU_S0_SMALL = 250.0;
static const float CL_CU_BODY = 0.25;
// clouds-0015 (density.rs CU_TOP_*): soft per-cloud cap.
static const float CL_CU_TOP_MIN = 0.6;
static const float CL_CU_TOP_MAX = 0.85;
static const float CL_CU_TOP_GROW = 2000.0;
static const float CL_CU_LEAN = 0.04; // m per m of height and m/s of shear
static const float CL_RIDGE_GAIN = 0.4;
static const float CL_CU_LWC1 = 0.6e-3;
static const float CL_CU_BILLOW_AMP = 0.2;
// ADR 0098: puff displacement (m) of the octaves at 1600, 800, 400 / 200, 100, 50 / 25, 12.5 m
// (about 0.2 to 0.4 of the wavelength, more for the small ones), and a bound on the push.
static const float3 CL_PUFF_AMP0 = float3(420.0, 330.0, 170.0);
static const float3 CL_PUFF_AMP1 = float3(80.0, 42.0, 22.0);
static const float3 CL_PUFF_AMP2 = float3(12.0, 6.5, 0.0);
static const float CL_PUFF_MAX = 460.0;
static const float CL_CIRRUS_TAU = 0.35;
static const float2 CL_CIRRUS_MEAN = float2(0.187, 0.504); // density.rs
static const uint CL_PUFF_MEAN = 32u + 51u * 15u;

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
    float sig1;    // clouds-0012: cumulus extinction 1 km above the base (1/m); high layer: path of the near sheet
    float ridge;   // ADR 0098: coverage excess per km of terrain height over its surroundings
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

float cl_quantile(uint table, float u)
{
    float t = clamp(u, 0.0, 1.0) * float(CL_CDF_N - 1u);
    uint i = min(uint(floor(t)), CL_CDF_N - 2u);
    float f = t - float(i);
    return lerp(cl_tables[table + i], cl_tables[table + i + 1u], f);
}
float cl_inv_cdf(float u) { return cl_quantile(CL_TABLE_INV, u); }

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
    L.ridge = l == 0u ? CL_RIDGE_GAIN * convective * (1.0 - cl_smoothstep(0.08, 0.32, v[7])) : 0.0;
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
    if (l == 2u && cl_pf(27u) > 0.0)
    {
        // ADR 0098: broken high cloud is thin cirrus, near-overcast sheets keep the full water path.
        // Far away the same mean depth: margin and fibres leave this share of the path, by cover.
        float thin = 1.0 - cl_smoothstep(0.5, 0.9, L.cc);
        L.sig1 = lerp(tau, CL_CIRRUS_TAU * (1.0 - exp(-tau / CL_CIRRUS_TAU)), thin);
        tau = L.sig1 * lerp(1.0, CL_CIRRUS_MEAN.x + CL_CIRRUS_MEAN.y * sqrt(saturate(L.cc)), thin);
    }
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
static const float CL_N_MAX = 1.208; // noise.rs N_MAX = 128 / 106, rounded up
float cl_cover_excess(uint l, float3 dcov, float fc, float2 off, float floor_)
{
    if (fc <= 0.0) return -1e9;
    if (fc >= 1.0) return 1e9;
    uint base = CL_OCT + l * 4u * CL_OCT_WORDS;
    float thr = cl_inv_cdf(1.0 - fc) + off.y;
    float a2 = cl_pf(base + 2u * CL_OCT_WORDS + 13u) * CL_N_MAX;
    float a3 = cl_pf(base + 3u * CL_OCT_WORDS + 13u) * CL_N_MAX;
    float a1 = cl_pf(base + CL_OCT_WORDS + 13u) * CL_N_MAX;
    float partial = cl_octave(base, dcov);
    float need = thr + floor_ - 1e-3;
    if (partial + a1 + a2 + a3 < need) return -1e9;
    partial += cl_octave(base + CL_OCT_WORDS, dcov);
    if (partial + a2 + a3 < need) return -1e9;
    partial += cl_octave(base + 2u * CL_OCT_WORDS, dcov);
    if (partial + a3 < need) return -1e9;
    partial += cl_octave(base + 3u * CL_OCT_WORDS, dcov);
    return partial - thr;
}

// Coverage excess of a cumulus layer (noise.rs cumulus_excess): the fine octaves shape clouds but
// make none of their own. y: the excess of the 8 + 4 km octaves alone.
float2 cl_cumulus_excess(uint l, float3 dcov, float fc, float2 off)
{
    uint b = CL_OCT + l * 4u * CL_OCT_WORDS;
    float body = cl_octave(b, dcov) + cl_octave(b + CL_OCT_WORDS, dcov) - (cl_quantile(CL_TABLE_INV_CU, 1.0 - fc) + off.y);
    float fine = cl_octave(b + 2u * CL_OCT_WORDS, dcov) + cl_octave(b + 3u * CL_OCT_WORDS, dcov);
    float2 e = float2(body + (fine > 0.0 ? fine * cl_smoothstep(CL_CU_GATE.x, CL_CU_GATE.y, body) : fine), body);
    return fc <= 0.0 ? float2(-1e9, -1e9) : (fc >= 1.0 ? float2(1e9, 1e9) : e);
}

// Billow displacement in metres (noise.rs billow).
float cl_billow(uint l, float3 d, float fp, out float coarse)
{
    coarse = 0.0;
    // Billow octaves follow the 12 cover and 9 erosion octaves (gpu.rs param_words).
    uint base = CL_OCT + 21u * CL_OCT_WORDS + l * 8u * CL_OCT_WORDS;
    float acc = 0.0;
    for (uint j = 0u; j < 8u; j++)
    {
        float lam = 1600.0 / float(1u << j);
        float w = cl_weight(lam, fp);
        float n = w > 0.0 ? cl_octave_raw(base + j * CL_OCT_WORDS, d) : 0.0;
        float v = w * CL_CU_BILLOW_AMP * lam * pow(1600.0 / lam, 0.3) * (0.8 - abs(n) / 0.3);
        acc += v;
        if (lam >= 200.0) coarse += v;
    }
    return acc;
}

// How open the last evaluated cumulus sample is to its surroundings (ADR 0098): below 1 in the
// creases between puffs, above on their crowns. Only the marcher's lighting reads it.
static float cl_openness;
// Height of that sample over the cloud's own depth (at most 1 km of it), -1 for other clouds:
// the shaded underside is the lowest part of each cloud, not of the weather layer.
static float cl_rise;

// Puff displacement in metres (noise.rs puff, ADR 0098): round bulges with sharp creases, three
// octaves per fetch. `coarse`: the part of the 1600 to 400 m octaves.
float cl_puff(uint l, float3 d, float fp, out float coarse)
{
    float3 mean = float3(cl_pf(CL_PUFF_MEAN), cl_pf(CL_PUFF_MEAN + 1u), cl_pf(CL_PUFF_MEAN + 2u));
    float acc = 0.0;
    float open = 1.0;
    coarse = 0.0;
    [ForceUnroll]
    for (uint k = 0u; k < 3u; k++)
    {
        float lam = k == 0u ? 1600.0 : (k == 1u ? 200.0 : 25.0);
        float3 w = float3(cl_weight(lam, fp), cl_weight(0.5 * lam, fp), k == 2u ? 0.0 : cl_weight(0.25 * lam, fp));
        if (w.x > 0.0)
        {
            uint b = CL_OCT + (45u + 3u * l + k) * CL_OCT_WORDS;
            float3 y = cl_pf3(b + 10u) + float3(dot(cl_pf3(b), d), dot(cl_pf3(b + 3u), d), dot(cl_pf3(b + 6u), d)) * cl_pf(b + 9u);
            float3 p = w * (cl_puff_tap(y) - mean);
            acc += dot(p, k == 0u ? CL_PUFF_AMP0 : (k == 1u ? CL_PUFF_AMP1 : CL_PUFF_AMP2));
            open += dot(p, k == 0u ? float3(0.5, 0.8, 0.8) : (k == 1u ? float3(0.45, 0.2, 0.1) : float3(0.0, 0.0, 0.0)));
        }
        if (k == 0u) coarse = acc;
    }
    cl_openness = clamp(open, 0.3, 1.25);
    return acc;
}

// density.rs cumulus_reach (ADR 0098): distance (m) along the surface normal inside the smooth
// dome of a cloud whose edge is s0 away. The dome is sqrt(s0 S0), saturating at a cap that
// grows with the cloud; its inverse gives the distance from the edge needed at height hz.
float cl_cumulus_reach(float s0, float hz, float thick, float dome)
{
    float cap = thick * (CL_CU_TOP_MIN + (CL_CU_TOP_MAX - CL_CU_TOP_MIN) * cl_smoothstep(0.0, CL_CU_TOP_GROW, s0));
    float hc = min(max(hz, 0.0), 0.99 * cap);
    float x = hc / cap;
    float x4 = x * x * x * x;
    float g = 1.0 / sqrt(1.0 - x4);
    float need = hc * hc / dome * g;
    float slope = 2.0 * hc / dome * g * (1.0 + x4 / (1.0 - x4));
    float reach = (s0 - need) / sqrt(1.0 + slope * slope) - max(hz - 0.99 * cap, 0.0);
    // The dome is convex, so every tangent plane bounds the distance. The one above is nearly
    // level close to the cap; the one at s0 and the edge itself keep the top from spreading.
    float t = sqrt(max(s0, 1.0) * dome);
    float ts = 0.5 * dome / t;
    reach = min(reach, (t - hz) / sqrt(1.0 + ts * ts));
    return s0 < 0.0 ? min(reach, s0) : reach;
}

float cl_cumulus_sigma(float s0, float reach, float dome, float puff, float coarse, float hz, float fp, float sig1)
{
    // Condensation level: flat, lifted a little where the lobes part.
    float fine = puff - coarse;
    float base = clamp(80.0 - 0.45 * coarse - 0.35 * fine, 0.0, 420.0);
    // Puffs belong to a parent: outside the outline their push fades out, so none float alone.
    float push = puff * (0.55 + 0.45 * cl_smoothstep(0.0, 400.0, hz));
    if (push > 0.0) push *= cl_smoothstep(-120.0, 200.0, s0);
    float s = min(reach + push, hz - base);
    if (s <= 0.0) return 0.0;
    // Growing towers have a crisp skin; the thin rim of the base and the scraps beside a cloud
    // are mixing with dry air and fade out over a hundred metres.
    // The skin also frays where the small puffs draw back.
    float dry = cl_smoothstep(500.0, -150.0, s0) + 0.5 * cl_smoothstep(500.0, 0.0, hz) + 0.6 * cl_smoothstep(0.0, -50.0, fine) * cl_smoothstep(100.0, 700.0, hz);
    float edge = cl_smoothstep(0.0, max(1.5 * fp, 25.0 + 110.0 * dry), s) * (1.0 - 0.94 * cl_smoothstep(250.0, -200.0, s0));
    cl_rise = saturate(hz / clamp(sqrt(max(s0, 0.0) * dome), 350.0, 1000.0));
    // The even light under a base hides its creases.
    cl_openness = lerp(1.0, cl_openness, cl_smoothstep(50.0, 700.0, hz));
    return sig1 * pow(max(hz - 0.5 * base, 20.0) / 1000.0, 2.0 / 3.0) * edge;
}

// ADR 0169: cumulus as rising air. Constants as in thermals.rs.
static const uint CL_THERMAL = CL_PUFF_MEAN + 3u; // per size: cell of the anchor (int3), place in it (float3)
static const float4 CL_TH_BIG = float4(1900.0, 330.0, 1.1844, 11.0);   // cell m, smallest radius m, log2(largest / smallest), seed
static const float4 CL_TH_SMALL = float4(820.0, 120.0, 1.4285, 12.0);
static const float CL_TH_GROUP = 2.4;
static const uint CL_TUNE = CL_THERMAL + 12u;

uint4 cl_pcg4d(uint4 v)
{
    v = v * 1664525u + 1013904223u;
    v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z;
    v ^= v >> 16u;
    v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z;
    return v;
}

// Adds the entraining plumes of one size near the column at dcol, at height z over the base.
// acc: strength (m), strength of ageing plumes (m), strength x top height (m^2).
void cl_plumes(uint k, float4 size, uint l, float3 dcol, float z, float moist, inout float3 acc)
{
    uint b = CL_OCT + k * CL_OCT_WORDS;
    uint a = CL_THERMAL + 6u * k;
    float3 y = cl_pf3(a + 3u) + float3(dot(cl_pf3(b), dcol), dot(cl_pf3(b + 3u), dcol), dot(cl_pf3(b + 6u), dcol)) / size.x;
    float3 lo = floor(y - 0.5);
    int3 cell = int3(int(cl_word(a)), int(cl_word(a + 1u)), int(cl_word(a + 2u))) + int3(lo);
    [ForceUnroll]
    for (uint i = 0u; i < 8u; i++)
    {
        int3 q = int3(int(i & 1u), int((i >> 1u) & 1u), int(i >> 2u));
        uint4 h = cl_pcg4d(uint4(uint3(cell + q), uint(size.w) + 16u * l));
        float4 u = float4(h & 0xffffu) / 65536.0;
        float4 v = float4(h >> 16u) / 65536.0;
        float age = frac(cl_pf(15u) / lerp(1100.0, 2600.0, u.w) + v.w);
        float r = size.y * exp2(size.z * pow(v.x, cl_pf(CL_TUNE))) * cl_smoothstep(0.0, 0.3, age) * (1.0 - cl_smoothstep(0.72, 1.0, age));
        float3 off = (y - lo - float3(q) - 0.25 - 0.5 * u.xyz) * size.x;
        float top = (120.0 + r * (0.7 + 1.5 * v.y * v.y) * moist) * (0.55 + 0.45 * cl_smoothstep(0.0, 0.45, age));
        float wide = max(r, 1.0) * (0.92 + 0.22 * saturate(z / top));
        float up = max(z - (top - 0.8 * r), 0.0) / (0.8 * max(r, 1.0));
        float g = max(1.0 - 0.36 * (dot(off, off) / (wide * wide) + up * up), 0.0);
        g *= g * r * step(20.0, r);
        acc += g * float3(1.0, cl_smoothstep(0.55, 0.95, age), top);
    }
}

// Liquid cumulus extinction (thermals.rs thermal_sigma). dcol: column point, d: air point,
// both in the moving air; z: height over the condensation level.
float cl_thermal_sigma(uint l, float3 dcol, float3 d, float z, float fc, float2 off, float fp, float sig1)
{
    if (z <= 0.0 || fc <= 0.0) return 0.0;
    uint b = CL_OCT + l * 4u * CL_OCT_WORDS;
    float area = 1.0 - pow(1.0 - min(fc, 0.999), CL_TH_GROUP);
    float m = cl_octave(b, dcol) + cl_octave(b + CL_OCT_WORDS, dcol) - (cl_quantile(CL_TABLE_INV_GROUP, 1.0 - area) + off.y);
    if (m < -0.25) return 0.0;
    float3 acc = float3(0.0);
    float moist = 1.0 + cl_pf(CL_TUNE + 1u) * cl_smoothstep(0.1, 0.8, m);
    cl_plumes(0u, CL_TH_BIG, l, dcol, z, moist, acc);
    cl_plumes(1u, CL_TH_SMALL, l, dcol, z, moist, acc);
    float old = acc.y / (acc.x + 60.0);
    float g = cl_smoothstep(-0.12, 0.3, m);
    float s = acc.x * cl_pf(CL_TUNE + 2u) * (0.7 + 0.3 * g) + cl_pf(CL_TUNE + 3u) * g * (1.0 - cl_smoothstep(0.0, 700.0 + cl_pf(CL_TUNE + 4u) * cl_smoothstep(0.1, 1.0, m), z))
            - (lerp(620.0, cl_pf(CL_TUNE + 5u), g) - 260.0 * cl_smoothstep(0.25, 1.1, m) + 0.07 * z);
    if (s <= -60.0) return 0.0;
    float3 warp = float3(0.0);
    float n = 0.0;
    uint t = CL_OCT + (21u + 8u * l) * CL_OCT_WORDS;
    [ForceUnroll]
    for (uint j = 1u; j < 7u; j++)
    {
        float lam = 1600.0 / float(1u << j);
        float w = cl_weight(lam, fp);
        if (w > 0.0)
        {
            uint a = t + j * CL_OCT_WORDS;
            float3 e = d + warp;
            float4 f = cl_sample4(cl_pf3(a + 10u) + float3(dot(cl_pf3(a), e), dot(cl_pf3(a + 3u), e), dot(cl_pf3(a + 6u), e)) * cl_pf(a + 9u));
            float c = abs(f.x) / 0.3;
            float amp = lam * (j == 1u ? 0.17 : (j < 4u ? 0.25 : 0.22));
            n += w * amp * lerp(min(c, 2.2) - cl_pf(CL_TUNE + 6u), 0.9 * (0.35 - c), j > 1u ? old : 0.0);
            warp += (0.28 * lam * w) * f.yzw;
        }
    }
    n *= 0.45 + 0.55 * cl_smoothstep(0.0, 350.0, z);
    // Creases cut the skin, never through a body: no loose crumbs.
    s += n > 0.0 ? n * cl_smoothstep(-60.0, 200.0, s) : max(n, -cl_pf(CL_TUNE + 7u) * max(s, 0.0) - 150.0);
    if (s <= 0.0) return 0.0;
    float lcl = 40.0 + 25.0 * clamp(m, -0.5, 1.0);
    float edge = cl_smoothstep(0.0, max(lerp(22.0, 170.0, old * old), 1.5 * fp), s)
               * cl_smoothstep(lcl - 20.0, lcl + 30.0, z - 0.35 * max(0.0, 120.0 - s));
    cl_openness = 1.0;
    cl_rise = saturate(z / clamp((acc.z + 7.5e4) / (acc.x + 150.0), 350.0, 1000.0));
    return sig1 * pow(max(z, 20.0) / 1000.0, 2.0 / 3.0) * edge;
}

// density.rs sheet_sigma (high layer).
float cl_sheet_sigma(float e, float lift_m, float h, float z0, float z1, float fp, float tau, float thin)
{
    float hh = 0.5 * min(z1 - z0, 2000.0);
    float half_t = min(0.84 * hh, lerp(250.0 + 0.56 * hh * cl_smoothstep(0.0, 0.8, e), 150.0, thin));
    float center = z0 + hh + clamp(lift_m, half_t - hh, hh - half_t);
    float ramp = min(max(100.0, 1.5 * fp), half_t);
    float mask = cl_smoothstep(-0.05, 0.05, e);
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
    if (L.ridge > 0.0) L.off -= L.ridge * cl_ridge(o);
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
    if (prof <= 0.0) return 0.0;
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
        float3 drift = travel * rsqrt(1.0 + 24.0 * z * z + dot(travel, travel) / (7000.0 * 7000.0));
        shift += drift;
        if (wcu > 0.0)
        {
            uint oct = CL_OCT + (21u + l * 8u) * CL_OCT_WORDS;
            bend = cl_octave_raw(oct, o - L.d);
            shift += 0.32 * wcu * bend * cross(normalize(cl_pf3(0u) + o), drift);
        }
    }
    float strat = 0.0;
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
        float ex = cl_cover_excess(l, dcov_geom - adv, L.cc, L.off, -0.75);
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
                float billow = cl_billow(l, o - adv - slip, fp, coarse);
                float relief = (coarse + 0.55 * (billow - coarse)) / max(L.z1 - L.z0, 1200.0);
                float depth = cl_smoothstep(0.08, 1.18, ex);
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
        // Towers lean downshear as they rise (ADR 0098).
        if (l < 2u) shift += L.shear * (CL_CU_LEAN * (h - L.z0));
        if (l == 2u)
        {
            float ex = cl_cover_excess(l, dcov_geom - shift, L.cc, L.off, -0.12);
            // ADR 0098: the path of thin cirrus rises slowly from the margin (cl_layer_from_fields).
            float thin = 1.0 - cl_smoothstep(0.5, 0.9, L.cc);
            cu = L.sig1 * lerp(1.0, cl_smoothstep(-0.08, 0.55, ex), thin)
               * cl_sheet_sigma(ex, 400.0 * bend, h, L.z0, L.z1, fp, 1.0, thin);
            if (cu > 0.0)
            {
                // Project the shear onto a common plane. The three filtered
                // erosion taps replace eight isotropic billow octaves.
                float center = L.z0 + 0.5 * min(L.z1 - L.z0, 2000.0);
                float3 air = o - shift - normalize(cl_pf3(0u) + o) * (h - center);
                float streak = cl_erosion(l, air, fp) - 1.0;
                float fibre = saturate(0.42 + 2.6 * streak);
                // The mean of the square loses what the filtered octaves held.
                float3 w = float3(cl_weight(800.0, fp), cl_weight(400.0, fp), cl_weight(200.0, fp));
                float lost = dot(1.0 - w * w, float3(0.0649, 0.02535, 0.00913));
                cu *= lerp(clamp(1.0 + 5.0 * streak, 0.03, 1.97), 3.4 * (fibre * fibre + lost), thin);
            }
        }
        else if (cl_pf(13u) > 0.0)
        {
            cu = cl_thermal_sigma(l, dcov_geom - shift, o - shift, h - L.z0, L.cc, L.off, fp, L.sig1);
        }
        else
        {
            float2 e = cl_cumulus_excess(l, dcov_geom - shift, L.cc, L.off);
            float ex = e.x;
            // Below the largest puff push.
            if (ex > -0.16)
            {
                // Where the 8 + 4 km field barely makes a cloud, it stays low.
                float dome = lerp(CL_CU_S0_SMALL, CL_CU_S0, cl_smoothstep(0.0, CL_CU_BODY, e.y));
                float s0 = ex / CL_CU_GRAD;
                float reach = cl_cumulus_reach(s0, h - L.z0, L.z1 - L.z0, dome);
                if (reach > -CL_PUFF_MAX)
                {
                    float bc;
                    float b = cl_puff(l, o - shift, fp, bc);
                    cu = cl_cumulus_sigma(s0, reach, dome, b, bc, h - L.z0, fp, L.sig1);
                }
            }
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
