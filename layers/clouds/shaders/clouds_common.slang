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

[[vk::binding(0, CLOUDS_SET)]] StructuredBuffer<uint> cl_params;
uint cl_word(uint i) { return cl_params[i]; }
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

static const float CL_COVER_LAMBDA[4] = { 8000.0, 4000.0, 2000.0, 1000.0 };
static const float CL_EROSION_LAMBDA[3] = { 800.0, 400.0, 200.0 };
// clouds-0012 cumulus shape (density.rs CU_*, noise.rs CU_BILLOW_*).
static const float CL_CU_GRAD = 3.4e-4;
static const float CL_CU_CELL_W[4] = { 0.0, 1.0, 1.0, 0.75 };
static const float CL_CU_CELL_STD = 0.4430;
static const float CL_CU_CELL_GRAD = 9.1e-4;
static const float CL_CU_CELL_BIAS = 170.0;
static const float CL_CU_S0 = 1600.0;
static const float CL_CU_ASPECT = 1.0;
static const float CL_CU_BASE_ROUND = 120.0;
static const float CL_CU_LWC1 = 0.6e-3;
static const float CL_CU_BILLOW_AMP = 0.2;
static const float CL_CU_BILLOW_LAMBDA[8] = { 1600.0, 800.0, 400.0, 200.0, 100.0, 50.0, 25.0, 12.5 };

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
    float w[4];
    uint s = 0u;
    bool counting = true;
    for (uint k = 0u; k < 4u; k++)
    {
        w[k] = cl_weight(CL_COVER_LAMBDA[k], fp);
        if (counting && w[k] >= 1.0) s++; else counting = false;
    }
    if (s == 0u && w[0] <= 0.0) return clamp(fc0, 0.0, 1.0);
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
    if (s == 4u || w[s] <= 0.0) return p_s;
    float next = partial + cl_octave(base + s * CL_OCT_WORDS, dcov);
    float thr_s1 = thr0 + (open ? (s + 1u <= 1u ? off.x : off.y) : 0.0);
    float p_s1 = 1.0 - cl_cdf(s + 1u, thr_s1 - next);
    return p_s + (p_s1 - p_s) * w[s];
}

float cl_erosion(uint l, float3 d, float fp)
{
    float m = 1.0;
    uint base = CL_OCT + 12u * CL_OCT_WORDS + l * 3u * CL_OCT_WORDS;
    for (uint j = 0u; j < 3u; j++)
    {
        float w = cl_weight(CL_EROSION_LAMBDA[j], fp);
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
ClLayer cl_layer_from_fields(float v[10], float r_liq, float r_ice, float3 e, float3 nn, float dt, uint l, float land)
{
    ClLayer L;
    L.tau = 0.0;
    // params word 27: CloudParams::fine_shapes (0 or 1)
    L.cu = cl_pf(27u) * (l >= 2u ? 1.0 : cl_smoothstep(0.3, 0.6, land) * (1.0 - cl_smoothstep(0.6, 0.9, v[1])));
    L.sig1 = 1.5 * CL_CU_LWC1 / (1000.0 * r_liq);
    L.c0 = v[0];
    L.cc = v[1];
    L.off = float2(v[2], v[3]);
    L.z0 = v[4];
    L.z1 = v[5];
    L.icef = v[7];
    L.d = (e * v[8] + nn * v[9]) * dt;
    L.sigma_l = 0.0;
    if ((L.cc <= 0.0 && L.c0 <= 0.0) || L.z1 <= L.z0) return L;
    float w = v[6] * 1e-3;
    float tau = 1.5 * w * ((1.0 - L.icef) / (1000.0 * r_liq) + L.icef / (917.0 * r_ice));
    if (tau <= 0.0) return L;
    L.sigma_l = tau / ((L.z1 - L.z0) * CL_PROFILE_INTEGRAL);
    L.tau = tau;
    return L;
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
float cl_cover_excess(uint l, float3 dcov, float fc, float2 off)
{
    if (fc <= 0.0) return -1e9;
    if (fc >= 1.0) return 1e9;
    uint base = CL_OCT + l * 4u * CL_OCT_WORDS;
    float partial = 0.0;
    for (uint k = 0u; k < 4u; k++)
        partial += cl_octave(base + k * CL_OCT_WORDS, dcov);
    return partial - (cl_inv_cdf(1.0 - fc) + off.y);
}

// noise.rs inv_norm (Acklam).
float cl_inv_norm(float p)
{
    p = clamp(p, 1e-7, 1.0 - 1e-7);
    float pt = min(p, 1.0 - p);
    if (pt < 0.02425)
    {
        float q = sqrt(-2.0 * log(pt));
        float v = (((((-7.784894002430293e-3 * q - 3.223964580411365e-1) * q - 2.400758277161838) * q - 2.549732539343734) * q + 4.374664141464968) * q + 2.938163982698783)
                / ((((7.784695709041462e-3 * q + 3.224671290700398e-1) * q + 2.445134137142996) * q + 3.754408661907416) * q + 1.0);
        return p < 0.5 ? v : -v;
    }
    float q = p - 0.5;
    float r = q * q;
    return (((((-3.969683028665376e1 * r + 2.209460984245205e2) * r - 2.759285104469687e2) * r + 1.383577518672690e2) * r - 3.066479806614716e1) * r + 2.506628277459239) * q
         / (((((-5.447609879822406e1 * r + 1.615858368580409e2) * r - 1.556989798598866e2) * r + 6.680131188771972e1) * r - 1.328068155288572e1) * r + 1.0);
}

// Cumulus cell edge distance in metres (noise.rs cumulus_cell_m).
float cl_cumulus_cell(uint l, float3 dcov, float fc)
{
    if (fc <= 0.0) return -1e9;
    if (fc >= 1.0) return 1e9;
    uint base = CL_OCT + l * 4u * CL_OCT_WORDS;
    float f = 0.0;
    for (uint k = 1u; k < 4u; k++)
        f += CL_CU_CELL_W[k] * cl_octave_raw(base + k * CL_OCT_WORDS, dcov);
    return (f - CL_CU_CELL_STD * cl_inv_norm(1.0 - fc)) / CL_CU_CELL_GRAD - CL_CU_CELL_BIAS;
}

// Billow displacement in metres (noise.rs billow).
float cl_billow(uint l, float3 d, float fp)
{
    // Billow octaves follow the 12 cover and 9 erosion octaves (gpu.rs param_words).
    uint base = CL_OCT + 21u * CL_OCT_WORDS + l * 8u * CL_OCT_WORDS;
    float acc = 0.0;
    for (uint j = 0u; j < 8u; j++)
    {
        float lam = CL_CU_BILLOW_LAMBDA[j];
        // Faded one octave earlier than the other noise (noise.rs billow: ridged creases).
        float w = cl_weight(0.5 * lam, fp);
        float n = w > 0.0 ? cl_octave_raw(base + j * CL_OCT_WORDS, d) : 0.0;
        acc += w * CL_CU_BILLOW_AMP * lam * pow(1600.0 / lam, 0.3) * (0.8 - abs(n) / 0.3);
    }
    return acc;
}

// density.rs cumulus_sigma.
float cl_cumulus_sigma(float s0, float billow_m, float hz, float thick, float fp, float sig1)
{
    // Inward billow pushes reach at most half the coverage depth plus 60 m (no tunnels).
    float s = s0 + max(billow_m, -(0.5 * max(s0, 0.0) + 60.0)) * (0.35 + 0.65 * cl_smoothstep(0.0, 400.0, hz));
    if (s <= 0.0) return 0.0;
    // sqrt softened at the edge (slope at most 0.5 sqrt(S0 / 25 m) = 4): f32 rounding of s near 0
    // must not flip the 8 m edge ramp (CPU parity).
    float top = min(CL_CU_ASPECT * (sqrt((s + 25.0) * CL_CU_S0) - sqrt(25.0 * CL_CU_S0)), thick);
    // Lumpy base: 6% of the outward billow push (up to about 40 m), flat on average.
    float base = 0.5 * max(CL_CU_BASE_ROUND - s, 0.0) + 0.06 * max(billow_m, 0.0);
    float m = min(top - hz, hz - base);
    float edge = cl_smoothstep(0.0, max(1.5 * fp, 8.0), m);
    if (edge <= 0.0) return 0.0;
    return sig1 * pow(max(hz, 20.0) / 1000.0, 2.0 / 3.0) * edge;
}

// density.rs sheet_sigma (high layer).
float cl_sheet_sigma(float e, float billow_m, float h, float z0, float z1, float fp, float tau)
{
    float s = e / CL_CU_GRAD + 0.5 * billow_m;
    if (s <= 0.0) return 0.0;
    float hh = 0.5 * min(z1 - z0, 2000.0);
    float half_t = min(hh, 0.25 * s);
    float m = half_t - abs(h - (z0 + hh));
    return tau / 500.0 * cl_smoothstep(0.0, max(1.5 * fp, 100.0), m);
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
    float hn = (h - L.z0) / (L.z1 - L.z0);
    float prof = cl_profile(hn);
    if (prof <= 0.0) return 0.0;
    float wcu = L.cu * cl_weight(CL_COVER_LAMBDA[3], fp);
    float strat = 0.0;
    if (wcu < 1.0)
    {
        float cov = cl_coverage(l, dcov_geom - L.d, L.c0 * prof, L.cc * prof, L.off, fp);
        if (cov > 0.0) strat = L.sigma_l * cov * cl_erosion(l, o - L.d, fp);
    }
    float cu = 0.0;
    if (wcu > 0.0)
    {
        // Edge distance (m): cumulus cells, or the coverage excess for the high layer's sheets.
        // Gate below the largest billow push (0.8 x sum of amplitudes = 652 m): a gate the
        // billows can cross cuts clouds along a contour.
        float s0 = l == 2u ? cl_cover_excess(l, dcov_geom - L.d, L.cc, L.off) / CL_CU_GRAD
                           : cl_cumulus_cell(l, dcov_geom - L.d, L.cc);
        if (s0 > -735.0)
        {
            float b = cl_billow(l, o - L.d, fp);
            cu = l == 2u ? cl_sheet_sigma(s0 * CL_CU_GRAD, b, h, L.z0, L.z1, fp, L.tau)
                         : cl_cumulus_sigma(s0, b, h - L.z0, L.z1 - L.z0, fp, L.sig1);
        }
    }
    float vs = strat * (1.0 - wcu);
    float v = vs + cu * wcu;
    float vi = vs + (l == 2u ? cu * wcu : 0.0);
    icef_l = v > 0.0 ? vi * L.icef / v : 0.0;
    return v;
}

// Height above the ellipsoid of the point at offset o from the anchor: normal-section
// sphere of the anchor in the direction of o (gpu.rs precision scheme).
float cl_height(float3 o)
{
    float3 up = cl_pf3(3u);
    float3 ea = cl_pf3(6u);
    float3 na = cl_pf3(9u);
    float h_a = cl_pf(12u);
    float mr = cl_pf(13u);
    float nr = cl_pf(14u);
    float oe = dot(o, ea);
    float on = dot(o, na);
    float ou = dot(o, up);
    float hz2 = oe * oe + on * on;
    float rho = hz2 > 0.0 ? mr * nr * hz2 / (on * on * nr + oe * oe * mr) : mr;
    float r0 = rho + h_a;
    float oo = dot(o, o);
    float rr = sqrt(r0 * r0 + 2.0 * r0 * ou + oo);
    return h_a + (2.0 * r0 * ou + oo) / (rr + r0);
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
