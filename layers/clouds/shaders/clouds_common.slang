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
ClLayer cl_layer_from_fields(float v[10], float r_liq, float r_ice, float3 e, float3 nn, float dt)
{
    ClLayer L;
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
    return L;
}

// Extinction of layer l at height h, offset o from the anchor, column offset dcov_geom
// (early returns instead of `continue` in the caller's loop: with `continue`, the
// Slang -> SPIR-V -> naga chain produced a loop that never advanced and hung the GPU;
// which step mistranslates it is not yet isolated).
float cl_layer_sigma(ClLayer L, uint l, float h, float3 o, float3 dcov_geom, float fp)
{
    if (L.sigma_l <= 0.0) return 0.0;
    float hn = (h - L.z0) / (L.z1 - L.z0);
    float prof = cl_profile(hn);
    if (prof <= 0.0) return 0.0;
    float cov = cl_coverage(l, dcov_geom - L.d, L.c0 * prof, L.cc * prof, L.off, fp);
    if (cov <= 0.0) return 0.0;
    return L.sigma_l * cov * cl_erosion(l, o - L.d, fp);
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
