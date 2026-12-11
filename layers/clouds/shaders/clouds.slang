// Cloud density, GPU side (clouds-0005). Same function as layers/clouds/src/density.rs
// (f64 reference); input packing in src/gpu.rs. Storage buffers with manual interpolation, so
// texel fetches are exact; moving the volume and snapshot to hardware-filtered textures is a
// clouds-0006 decision that must re-measure the CPU/GPU tolerance.
//
// Bindings (set 0): 0 params (uint), 1 volume (uint, RGBA8 per texel), 2 tables (float),
// 3 window (float, 31 per snapshot node: per layer cover_lod0, cover, offset1, offset2, base, top, wp, ice,
// wind_u, wind_v; then land).

[[vk::binding(0, 0)]] StructuredBuffer<uint> cl_params;
[[vk::binding(1, 0)]] StructuredBuffer<uint> cl_volume;
[[vk::binding(2, 0)]] StructuredBuffer<float> cl_tables;
[[vk::binding(3, 0)]] StructuredBuffer<float> cl_window;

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

float cl_pf(uint i) { return asfloat(cl_params[i]); }
float3 cl_pf3(uint i) { return float3(cl_pf(i), cl_pf(i + 1u), cl_pf(i + 2u)); }

// Trilinear sample of channel ch at y (periods, wraps), decoded to zero-mean noise.
float cl_sample(uint ch, float3 y)
{
    float3 s = y * float(CL_VOL_N) - 0.5;
    float3 fl = floor(s);
    float3 f = s - fl;
    int3 ii = int3(fl);
    int n = int(CL_VOL_N);
    uint3 i0 = uint3(((ii % n) + n) % n);
    uint3 i1 = (i0 + 1u) % CL_VOL_N;
    uint sh = ch * 8u;
    float t[8];
    for (uint k = 0u; k < 8u; k++)
    {
        uint x = (k & 1u) != 0u ? i1.x : i0.x;
        uint yy = (k & 2u) != 0u ? i1.y : i0.y;
        uint z = (k & 4u) != 0u ? i1.z : i0.z;
        t[k] = float((cl_volume[(z * CL_VOL_N + yy) * CL_VOL_N + x] >> sh) & 0xffu);
    }
    float c00 = lerp(t[0], t[1], f.x);
    float c10 = lerp(t[2], t[3], f.x);
    float c01 = lerp(t[4], t[5], f.x);
    float c11 = lerp(t[6], t[7], f.x);
    float q = lerp(lerp(c00, c10, f.y), lerp(c01, c11, f.y), f.z);
    return (q - cl_pf(23u + ch)) / CL_Q_SCALE;
}

// Octave o (word base b): y = red + R d * inv_period, d = position minus the anchor's.
float cl_octave(uint b, float3 d)
{
    float3 r0 = cl_pf3(b);
    float3 r1 = cl_pf3(b + 3u);
    float3 r2 = cl_pf3(b + 6u);
    float ip = cl_pf(b + 9u);
    float3 y = cl_pf3(b + 10u) + float3(dot(r0, d), dot(r1, d), dot(r2, d)) * ip;
    return cl_pf(b + 13u) * cl_sample(cl_params[b + 14u], y);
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

// Snapshot node field (window-relative indices).
float cl_node(uint i, uint j, uint field)
{
    uint nw = cl_params[19u];
    return cl_window[(i * nw + j) * CL_NODE + field];
}

// Extinction of layer l at one point (early returns instead of `continue` in the caller's
// loop: with `continue`, the Slang -> SPIR-V -> naga chain produced a loop that never
// advanced and hung the GPU; which step mistranslates it is not yet isolated).
float cl_layer_sigma(uint l, uint i0, uint j0, float wts[4], float h, float3 o, float3 dcov_geom,
                     float3 e, float3 nn, float dt, float r_liq, float r_ice, float fp, out float icef)
{
    float v[10];
    for (uint fi = 0u; fi < 10u; fi++)
    {
        float acc = 0.0;
        for (uint k = 0u; k < 4u; k++)
            acc += wts[k] * cl_node(i0 + (k >> 1u), j0 + (k & 1u), l * CL_LAYER_FIELDS + fi);
        v[fi] = acc;
    }
    float c0 = v[0], cc = v[1], z0 = v[4], z1 = v[5], wp = v[6];
    icef = v[7];
    float2 off = float2(v[2], v[3]);
    if ((cc <= 0.0 && c0 <= 0.0) || z1 <= z0) return 0.0;
    float hn = (h - z0) / (z1 - z0);
    float prof = cl_profile(hn);
    if (prof <= 0.0) return 0.0;
    float w = wp * 1e-3;
    float tau = 1.5 * w * ((1.0 - icef) / (1000.0 * r_liq) + icef / (917.0 * r_ice));
    if (tau <= 0.0) return 0.0;
    float sigma_l = tau / ((z1 - z0) * CL_PROFILE_INTEGRAL);
    float3 d = (e * v[8] + nn * v[9]) * dt;
    float cov = cl_coverage(l, dcov_geom - d, c0 * prof, cc * prof, off, fp);
    if (cov <= 0.0) return 0.0;
    return sigma_l * cov * cl_erosion(l, o - d, fp);
}

// Cloud density at offset o (metres, ECEF axes) from the anchor, footprint fp (metres).
CloudSample cloud_density(float3 o, float fp)
{
    CloudSample res;
    res.sigma_t = 0.0;
    res.ice_fraction = 0.0;
    float3 a = cl_pf3(0u);
    float3 up = cl_pf3(3u);
    float3 ea = cl_pf3(6u);
    float3 na = cl_pf3(9u);
    float h_a = cl_pf(12u);
    float mr = cl_pf(13u);
    float nr = cl_pf(14u);
    float dt = cl_pf(15u);
    // Height: normal-section sphere of the anchor in the direction of o.
    float oe = dot(o, ea);
    float on = dot(o, na);
    float ou = dot(o, up);
    float hz2 = oe * oe + on * on;
    float rho = hz2 > 0.0 ? mr * nr * hz2 / (on * on * nr + oe * oe * mr) : mr;
    float r0 = rho + h_a;
    float oo = dot(o, o);
    float rr = sqrt(r0 * r0 + 2.0 * r0 * ou + oo);
    float h = h_a + (2.0 * r0 * ou + oo) / (rr + r0);
    // Geodetic latitude and longitude (Bowring) of the absolute position.
    float3 p = a + o;
    float pr = sqrt(p.x * p.x + p.y * p.y);
    float th = atan2(p.z * CL_A, pr * CL_B);
    float st = sin(th);
    float ct = cos(th);
    float lat = atan2(p.z + CL_EP2 * CL_B * st * st * st, pr - CL_E2 * CL_A * ct * ct * ct);
    float lon = atan2(p.y, p.x);
    // Bilinear taps in the window.
    float lon_deg = degrees(lon);
    if (lon_deg < 0.0) lon_deg += 360.0;
    float gy = (90.0 - degrees(lat)) / 0.25 - float(cl_params[16u]);
    float gx = lon_deg / 0.25 - float(cl_params[17u]);
    uint nh = cl_params[18u];
    uint nw = cl_params[19u];
    gy = clamp(gy, 0.0, float(nh - 1u));
    gx = clamp(gx, 0.0, float(nw - 1u));
    uint i0 = min(uint(floor(gy)), nh - 2u);
    uint j0 = min(uint(floor(gx)), nw - 2u);
    float ty = gy - float(i0);
    float tx = gx - float(j0);
    float wts[4] = { (1.0 - tx) * (1.0 - ty), tx * (1.0 - ty), (1.0 - tx) * ty, tx * ty };
    // Advection directions at the sample.
    float sl = sin(lat), cl = cos(lat), so = sin(lon), co = cos(lon);
    float3 e = float3(-so, co, 0.0);
    float3 nn = float3(-sl * co, -sl * so, cl);
    // Column-point offset from the anchor's: R_COV (p/|p| - a/|a|), cancellation free.
    float la = length(a);
    float lp = length(p);
    float dl = (2.0 * dot(a, o) + oo) / (lp + la);
    float3 dcov_geom = CL_R_COV * (o / lp - a * (dl / (lp * la)));
    float land = 0.0;
    for (uint k = 0u; k < 4u; k++)
        land += wts[k] * cl_node(i0 + (k >> 1u), j0 + (k & 1u), 30u);
    float r_liq = lerp(cl_pf(21u), cl_pf(20u), land);
    float r_ice = cl_pf(22u);
    float sigma = 0.0;
    float ice_acc = 0.0;
    for (uint l = 0u; l < 3u; l++)
    {
        float icef = 0.0;
        float val = cl_layer_sigma(l, i0, j0, wts, h, o, dcov_geom, e, nn, dt, r_liq, r_ice, fp, icef);
        sigma += val;
        ice_acc += val * icef;
    }
    res.sigma_t = sigma;
    res.ice_fraction = sigma > 0.0 ? ice_acc / sigma : 0.0;
    return res;
}
