// Shared water-surface optics (ocean spec, Decision 2). Mirrors
// layers/ocean/src/brdf.rs operation for operation (CPU vs GPU within 1e-3
// relative, ocean-0002). Vectors are in the local tangent frame (x east,
// y north, z up); l points to the sun, v to the viewer.
module water_surface;

static const float WS_PI = 3.14159265358979;
static const float N_SEAWATER = 1.3395;
static const float SIGMA2_MIN = 1.0e-3;

// Cox-Munk mean square slopes: (sigma2_up, sigma2_cross, wind azimuth from east).
public float3 slope_variance_total(float2 wind10, float surfactant)
{
    float w = sqrt(wind10.x * wind10.x + wind10.y * wind10.y);
    float s = clamp(surfactant, 0.0, 1.0);
    float up = (1.0 - s) * (3.16e-3 * w) + s * (0.005 + 0.78e-3 * w);
    float cr = (1.0 - s) * (0.003 + 1.92e-3 * w) + s * (0.003 + 0.84e-3 * w);
    float dir = w > 0.0 ? atan2(wind10.y, wind10.x) : 0.0;
    return float3(max(up, SIGMA2_MIN), max(cr, SIGMA2_MIN), dir);
}

// sigma2_brdf = total - resolved (Decision 4), floored.
public float3 sigma2_brdf(float3 total, float2 resolved)
{
    return float3(max(total.x - resolved.x, SIGMA2_MIN), max(total.y - resolved.y, SIGMA2_MIN), total.z);
}

public float water_fresnel(float cos_i, float n)
{
    float c = clamp(cos_i, 0.0, 1.0);
    float g2 = n * n - 1.0 + c * c;
    if (g2 <= 0.0)
        return 1.0;
    float g = sqrt(g2);
    float a = (g - c) / (g + c);
    float b = (c * (g + c) - 1.0) / (c * (g - c) + 1.0);
    return 0.5 * a * a * (1.0 + b * b);
}

// Numerical Recipes erfcc.
public float erfc_approx(float x)
{
    float z = abs(x);
    float t = 1.0 / (1.0 + 0.5 * z);
    float poly = -z * z - 1.2655122
        + t * (1.0000237
        + t * (0.37409196
        + t * (0.09678418
        + t * (-0.18628806
        + t * (0.27886807
        + t * (-1.13520398 + t * (1.48851587 + t * (-0.82215223 + t * 0.17087277))))))));
    float r = t * exp(poly);
    return x >= 0.0 ? r : 2.0 - r;
}

float sigma2_along(float3 w, float3 s)
{
    float sd = sin(s.z);
    float cd = cos(s.z);
    float h2 = w.x * w.x + w.y * w.y;
    if (h2 <= 0.0)
        return s.x;
    float cu = (w.x * cd + w.y * sd) / sqrt(h2);
    float cu2 = cu * cu;
    return s.x * cu2 + s.y * (1.0 - cu2);
}

public float smith_lambda(float3 w, float3 s)
{
    float cos_t = w.z;
    if (cos_t >= 1.0)
        return 0.0;
    float sin_t = sqrt(max(1.0 - cos_t * cos_t, 0.0));
    float a = cos_t / (sin_t * sqrt(2.0 * sigma2_along(w, s)));
    if (a > 6.0)
        return 0.0;
    return 0.5 * (exp(-a * a) / (a * sqrt(WS_PI)) - erfc_approx(a));
}

public float slope_pdf(float zx, float zy, float3 s)
{
    float sd = sin(s.z);
    float cd = cos(s.z);
    float zu = zx * cd + zy * sd;
    float zc = -zx * sd + zy * cd;
    return exp(-0.5 * (zu * zu / s.x + zc * zc / s.y)) / (2.0 * WS_PI * sqrt(s.x * s.y));
}

// Glint BRDF (1/sr): Cox-Munk slopes, Fresnel, height-correlated Smith.
public float water_brdf_glint(float n_water, float3 s, float3 l, float3 v)
{
    if (l.z <= 0.0 || v.z <= 0.0)
        return 0.0;
    float hx = l.x + v.x;
    float hy = l.y + v.y;
    float hz = l.z + v.z;
    float inv = 1.0 / sqrt(hx * hx + hy * hy + hz * hz);
    hx *= inv;
    hy *= inv;
    hz *= inv;
    float p = slope_pdf(-hx / hz, -hy / hz, s);
    float f = water_fresnel(l.x * hx + l.y * hy + l.z * hz, n_water);
    float g = 1.0 / (1.0 + smith_lambda(l, s) + smith_lambda(v, s));
    float c2 = hz * hz;
    return f * p * g / (4.0 * l.z * v.z * c2 * c2);
}

// Energy compensation lobe (stw_ocean::compensation::water_brdf_ms): dl and dv
// are D(mu, sigma2_along) fetched from the compensation table for l and v,
// moment the table moment at the isotropic sigma2. The table resource is wired
// in ocean-0005; this keeps the formula in one place.
public float water_brdf_ms(float dl, float dv, float moment)
{
    return moment > 0.0 ? dl * dv / (2.0 * WS_PI * moment) : 0.0;
}

public float water_sigma2_along(float3 w, float3 s)
{
    return sigma2_along(w, s);
}

// ---------------------------------------------------------------- upwelling

// Upwelling LUT texel (stw_ocean::bio::bake_lut): eight f16
// (100 Rrs_r, 100 Rrs_g, 100 Rrs_b, k_r, k_g, k_b, 0, 0) over log10(chl).
// Rrs: deep-water band Rrs (1/sr, signed: clear water is outside Rec.709 in red);
// k = a + bb (1/m) for the shallow-water term. One fetch per pixel.
public struct UpwellingSample
{
    public float3 rrs_deep;
    public float3 k;
};

public UpwellingSample upwelling_unpack(uint4 t)
{
    UpwellingSample o;
    o.rrs_deep = 0.01 * float3(f16tof32(t.x & 0xffff), f16tof32(t.x >> 16), f16tof32(t.y & 0xffff));
    o.k = float3(f16tof32(t.y >> 16), f16tof32(t.z & 0xffff), f16tof32(t.z >> 16));
    return o;
}

// Remote-sensing reflectance (1/sr) above the surface (mirror of
// stw_ocean::bio::upwelling_rrs_rgb): Lee et al. 1999 shallow-water attenuation,
// Lambertian bottom of albedo bottom_albedo at depth_m; cos_sun_w and cos_view_w
// are cosines of the in-water zenith angles. depth_m = +inf gives rrs_deep.
public float3 water_upwelling_rrs(UpwellingSample s, float depth_m, float3 bottom_albedo, float cos_sun_w, float cos_view_w)
{
    float3 r_dp = s.rrs_deep / (0.52 + 1.7 * s.rrs_deep);
    float3 u = (-0.0949 + sqrt(0.0949 * 0.0949 + 4.0 * 0.0794 * abs(r_dp))) / (2.0 * 0.0794);
    float3 du_c = 1.03 * sqrt(1.0 + 2.4 * u);
    float3 du_b = 1.04 * sqrt(1.0 + 5.4 * u);
    float3 att_c = exp(-(1.0 / cos_sun_w + du_c / cos_view_w) * s.k * depth_m);
    float3 att_b = exp(-(1.0 / cos_sun_w + du_b / cos_view_w) * s.k * depth_m);
    float3 r = r_dp * (1.0 - att_c) + bottom_albedo / WS_PI * att_b;
    return 0.52 * r / (1.0 - 1.7 * r);
}
