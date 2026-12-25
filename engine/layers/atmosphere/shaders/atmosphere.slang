// Shared atmosphere model (include-only). Units: km and 1/km, so f32 keeps 0.5 m
// resolution at Earth radius. Mirrors src/model.rs (CPU, f64); keep the two in sync.
//
// Geometry: a sphere of radius `bottom` (the local ground under the camera, fitted per
// frame by the caller) and a top shell at `top`. Heights `h` are above that ground.
// Rayleigh and ozone profiles are defined above sea level (alt = h + ground_alt);
// aerosol is defined above the local ground (spec open question 6, decided in
// atmosphere-0002). All three come from one density table on heights above the ground
// (atmosphere-0006: layered profiles; AtmosphereParams::density_nodes).

static const float PI = 3.14159265358979;
// cos(FORWARD_PEAK_DEG = 10 deg): the delta-M truncation angle of the aerosol phase (src/params.rs).
static const float FORWARD_PEAK_COS = 0.98480775301;
// atmosphere.multiscatter_lut (rgba16f) holds this many times the factor, so deep twilight stays
// above the half-float steps (lut_pass.rs MULTISCATTER_SCALE).
static const float MULTISCATTER_SCALE = 8192.0;
// Nodes of the density table, 1 km apart (src/params.rs PROFILE_NODES).
#define PROFILE_NODES 128

// Light in here is one value per band: four wavelengths, 620, 560, 460 and 440 nm (ADR 0144).
// It becomes linear Rec.709 only in scattered_to_rgb and beam_to_rgb below; a float4 is bands,
// a float3 is colour.
struct AtmosphereGpu
{
    float4 rayleigh;  // scattering at density 1 (1/km)
    float4 mie_sca;   // aerosol scattering at density 1 (1/km)
    float4 mie_ext;   // aerosol extinction at density 1 (1/km)
    float4 ozone;     // absorption at density 1 (1/km)
    float4 misc;      // aerosol forward-peak fraction (delta-M, atmosphere-0009)
    float4 radii;     // x: bottom radius (km); y: top radius (km); z: ground altitude above sea level (km)
    uint4 steps;      // x: transmittance samples; y: multiscatter samples per ray
    // Density table: node k at k km above the local ground: x ln Rayleigh density (1 at
    // sea level), y ln aerosol density (1 at the ground), z ozone density (1 at the peak).
    float4 profile[PROFILE_NODES];
    // Vertical column (km x relative density) from the ground to node k, per component as
    // in `profile` (column_nodes in src/params.rs).
    float4 column[PROFILE_NODES];
    // Rows r, g, b of the bands to linear Rec.709 matrix (BANDS_TO_RGB in src/params.rs).
    float4 to_rgb[3];
};

// Scattered light per unit top-of-atmosphere irradiance, bands to linear Rec.709 per unit
// irradiance of each channel. A deep red beam is outside Rec.709: blue stops at 0.
float3 scattered_to_rgb(AtmosphereGpu a, float4 l)
{
    return max(float3(dot(a.to_rgb[0], l), dot(a.to_rgb[1], l), dot(a.to_rgb[2], l)), 0.0);
}

// Transmittance of a beam, or of the air in front of a surface, bands to linear Rec.709: the
// colour that white light leaves with, 1 for no air.
float3 beam_to_rgb(AtmosphereGpu a, float4 t)
{
    float3 white = float3(dot(a.to_rgb[0], 1.0), dot(a.to_rgb[1], 1.0), dot(a.to_rgb[2], 1.0));
    return max(float3(dot(a.to_rgb[0], t), dot(a.to_rgb[1], t), dot(a.to_rgb[2], t)) / white, 0.0);
}

// Keeps every channel of a grazing sun at 2% of its luminance or more (gamut_floor in
// src/model.rs, which says why).
float3 gamut_floor(float3 e)
{
    float y = dot(e, float3(0.2126, 0.7152, 0.0722));
    float lo = min(e.r, min(e.g, e.b));
    float f = 0.02 * y;
    return lo >= f ? e : y + (y - f) / (y - lo) * (e - y);
}

struct Medium
{
    float4 sca_ray;
    float4 sca_mie;
    float4 extinction;
};

// Relative densities at height h (km) above the ground: x Rayleigh, y aerosol, z ozone.
// Linear between the table's nodes (in ln density for Rayleigh and aerosol: piecewise
// exponential), clamped at its ends. As Model::densities in src/model.rs.
float3 medium_densities(AtmosphereGpu a, float h)
{
    float x = clamp(h, 0.0, float(PROFILE_NODES - 1));
    uint i = min(uint(x), uint(PROFILE_NODES - 2));
    float4 p = lerp(a.profile[i], a.profile[i + 1], x - float(i));
    return float3(exp(p.x), exp(p.y), p.z);
}

// Vertical column (km x relative density) of each component from the ground to height h
// (km), exact for the interpolation of medium_densities.
float3 medium_column(AtmosphereGpu a, float h)
{
    float x = clamp(h, 0.0, float(PROFILE_NODES - 1));
    uint i = min(uint(x), uint(PROFILE_NODES - 2));
    float f = x - float(i);
    float4 p0 = a.profile[i];
    float4 p1 = a.profile[i + 1];
    float2 b = p1.xy - p0.xy;
    float2 bf = b * f;
    // integral over [0, f] of exp(p0 + b s) ds = exp(p0) (exp(b f) - 1) / b; series when b f is small.
    float2 g = select(abs(bf) < 1e-3, f * (1.0 + bf * (0.5 + bf / 6.0)), (exp(bf) - 1.0) / b);
    float oz = f * (p0.z + 0.5 * (p1.z - p0.z) * f);
    return a.column[i].xyz + float3(exp(p0.xy) * g, oz);
}

// Optical depth per band of the columns `c` (km x relative density: Rayleigh, aerosol, ozone);
// of densities, the extinction (1/km).
float4 optical_depth(AtmosphereGpu a, float3 c)
{
    return a.rayleigh * c.x + a.mie_ext * c.y + a.ozone * c.z;
}

Medium sample_medium(AtmosphereGpu a, float h)
{
    float3 d = medium_densities(a, h);
    Medium m;
    m.sca_ray = a.rayleigh * d.x;
    m.sca_mie = a.mie_sca * d.y;
    m.extinction = optical_depth(a, d);
    return m;
}

// Distance along (r, mu) to the sphere of radius `R` (outer root), or -1 if missed.
float distance_to_sphere_outer(float r, float mu, float R)
{
    float disc = r * r * (mu * mu - 1.0) + R * R;
    if (disc < 0.0)
        return -1.0;
    return -r * mu + sqrt(disc);
}

// Distance to the ground along (r, mu), or -1 if the ray does not hit it.
float distance_to_ground(float r, float mu, float bottom)
{
    float disc = r * r * (mu * mu - 1.0) + bottom * bottom;
    if (mu >= 0.0 || disc < 0.0)
        return -1.0;
    return max(0.0, -r * mu - sqrt(disc));
}

float distance_to_top(AtmosphereGpu a, float r, float mu)
{
    return max(0.0, distance_to_sphere_outer(r, mu, a.radii.y));
}

// ---- Transmittance LUT parameterisation (Bruneton 2017, also used by Hillaire 2020) ----

float unit_from_texel(float u, float n) { return (u - 0.5 / n) / (1.0 - 1.0 / n); }
float texel_from_unit(float x, float n) { return 0.5 / n + x * (1.0 - 1.0 / n); }

// Inputs are heights above the ground, not radii: in f32 km, r * r - bottom * bottom
// loses ~2.5 km^2 (2% of rho^2 at 10 m height), so every difference of squares is
// rewritten as a product of small terms.

// sqrt(top^2 - bottom^2): length of the horizontal ray from the ground to the top.
float horizon_length(AtmosphereGpu a)
{
    float top_h = a.radii.y - a.radii.x;
    return sqrt(top_h * (a.radii.y + a.radii.x));
}

// Distance to the top from height h along mu.
float distance_to_top_h(AtmosphereGpu a, float h, float mu)
{
    float r = a.radii.x + h;
    float top_h = a.radii.y - a.radii.x;
    float disc = r * r * mu * mu + (top_h - h) * (a.radii.y + r);
    return max(0.0, -r * mu + sqrt(max(disc, 0.0)));
}

float2 transmittance_uv(AtmosphereGpu a, float h, float mu, float2 size)
{
    float H = horizon_length(a);
    float rho = sqrt(max(h * (2.0 * a.radii.x + h), 0.0));
    float d = distance_to_top_h(a, h, mu);
    float d_min = (a.radii.y - a.radii.x) - h;
    float d_max = rho + H;
    float x_mu = (d - d_min) / max(d_max - d_min, 1e-6);
    float x_r = rho / H;
    return float2(texel_from_unit(x_mu, size.x), texel_from_unit(x_r, size.y));
}

// Texel -> ray. Returns the height h, rho = sqrt(r^2 - bottom^2), the distance d to the
// top, and r * mu, all without cancellation.
void transmittance_ray(AtmosphereGpu a, float2 uv, float2 size, out float h, out float rho, out float d, out float r_mu)
{
    float x_mu = unit_from_texel(uv.x, size.x);
    float x_r = unit_from_texel(uv.y, size.y);
    float H = horizon_length(a);
    rho = H * x_r;
    float r = sqrt(rho * rho + a.radii.x * a.radii.x);
    h = rho * rho / (r + a.radii.x);
    float d_min = (a.radii.y - a.radii.x) - h;
    float d_max = rho + H;
    d = d_min + x_mu * (d_max - d_min);
    r_mu = d == 0.0 ? r : (H * H - rho * rho - d * d) / (2.0 * d);
}

// How much more (or less) of the scattered light around a point aerosol sends along a view ray
// than an even phase function would (diffuse_aerosol in src/model.rs, which derives it).
float diffuse_aerosol(float mu_view, float mu_sun)
{
    float a = (0.48 - 0.38 * max(mu_sun, 0.0)) * saturate(1.0 + mu_sun / 0.1);
    return 1.0 - a * (1.5 * mu_view * mu_view - 0.5);
}

// The transmittance LUT stores ln of the three columns to the top (km x relative density:
// Rayleigh, aerosol, ozone) in Rgba32Float: no wavelength in it, so any number of bands reads
// one table, and linear interpolation of the logarithm is near exact for the exponential
// fall-off of grazing rays with tangent height (atmosphere-0003). Rgba32Float is not filterable
// without an extra device feature, so sampling is a manual bilinear fetch.
float3 columns_from_lut(Texture2D<float4> lut, AtmosphereGpu a, float height, float mu)
{
    uint w, h;
    lut.GetDimensions(w, h);
    float2 uv = transmittance_uv(a, height, mu, float2(w, h));
    float2 xy = clamp(uv * float2(w, h) - 0.5, float2(0.0, 0.0), float2(w - 1, h - 1));
    int2 i0 = int2(floor(xy));
    int2 i1 = min(i0 + 1, int2(w - 1, h - 1));
    float2 f = xy - float2(i0);
    float3 a00 = lut.Load(int3(i0.x, i0.y, 0)).rgb;
    float3 a10 = lut.Load(int3(i1.x, i0.y, 0)).rgb;
    float3 a01 = lut.Load(int3(i0.x, i1.y, 0)).rgb;
    float3 a11 = lut.Load(int3(i1.x, i1.y, 0)).rgb;
    return exp(lerp(lerp(a00, a10, f.x), lerp(a01, a11, f.x), f.y));
}

float4 transmittance_from_lut(Texture2D<float4> lut, AtmosphereGpu a, float height, float mu)
{
    return exp(-optical_depth(a, columns_from_lut(lut, a, height, mu)));
}

// Delta-M transmittance (atmosphere-0009): the aerosol forward peak (fraction misc) stays in
// the beam, exp(-(tau - f sigma_M D)), D = aerosol column. For light that is scattered again;
// never for the direct sun.
float4 transmittance_dm_from_lut(Texture2D<float4> lut, AtmosphereGpu a, float height, float mu)
{
    float3 c = columns_from_lut(lut, a, height, mu);
    return exp(-max(optical_depth(a, c) - a.misc * a.mie_sca * c.y, float4(0.0)));
}

// ---- Multiple-scattering LUT parameterisation (Hillaire 2020): (cos sun zenith, height) ----
// Two layers (ADR 0016): 0 = psi at ground albedo 0, 1 = d psi / d albedo. The cos sun
// zenith axis is quadratic about the horizon, mu = t |t| with t = 2x - 1, so texels crowd
// where psi falls by orders of magnitude at sunset (atmosphere-0009).

float ms_mu_from_unit(float x)
{
    float t = 2.0 * x - 1.0;
    return t * abs(t);
}

float ms_unit_from_mu(float mu_s)
{
    float m = clamp(mu_s, -1.0, 1.0);
    return 0.5 + 0.5 * sign(m) * sqrt(abs(m));
}

float2 multiscatter_uv(AtmosphereGpu a, float r, float mu_s, float2 size)
{
    float x = ms_unit_from_mu(mu_s);
    float y = clamp((r - a.radii.x) / (a.radii.y - a.radii.x), 0.0, 1.0);
    return float2(texel_from_unit(x, size.x), texel_from_unit(y, size.y));
}

// ---- Phase functions ----

float rayleigh_phase(float c) { return 3.0 / (16.0 * PI) * (1.0 + c * c); }

float hg_phase(float g, float c)
{
    float k = 1.0 + g * g - 2.0 * g * c;
    return (1.0 - g * g) / (4.0 * PI * k * sqrt(k));
}

// Aerosol phase table `atmosphere.mie_phase_lut` (N x 1, one channel per band, 1/sr): texel i holds the
// phase at scattering angle theta_i = pi (i / (N - 1))^2, which puts a quarter of the
// texels inside 9 deg for the diffraction peak (src/params.rs, MiePhaseTable).
float4 mie_phase_from_lut(Texture2D<float4> lut, SamplerState s, float cos_theta)
{
    uint w, h;
    lut.GetDimensions(w, h);
    float x = sqrt(acos(clamp(cos_theta, -1.0, 1.0)) / PI);
    return lut.SampleLevel(s, float2((x * float(w - 1) + 0.5) / float(w), 0.5), 0.0);
}

// ---- Rays from a point at height h (km above the local ground), without cancellation ----

// r(t)^2 - bottom^2 along the ray (r = bottom + h, r_mu = r * mu) at distance t.
float rho2_along(AtmosphereGpu a, float h, float r_mu, float t)
{
    return max(h * (2.0 * a.radii.x + h) + t * (t + 2.0 * r_mu), 0.0);
}

// Height above the ground from rho^2 = r^2 - bottom^2.
float height_from_rho2(AtmosphereGpu a, float rho2)
{
    return rho2 / (sqrt(rho2 + a.radii.x * a.radii.x) + a.radii.x);
}

// Whether the ray from height h along mu hits the ground; the distance when it does.
bool ground_hit_h(AtmosphereGpu a, float h, float mu, out float dist)
{
    float r = a.radii.x + h;
    float disc = r * r * mu * mu - h * (2.0 * a.radii.x + h);
    dist = max(0.0, -r * mu - sqrt(max(disc, 0.0)));
    return mu < 0.0 && disc >= 0.0;
}

// ---- Sky-view LUT parameterisation (Hillaire 2020, non-linear in elevation) ----
// x: relative azimuth from the sun, 0 to 180 deg, cos(az) = 1 - 2 u^2 (the sky is
// symmetric about the sun's vertical plane on a sphere). y: view zenith angle, horizon at
// v = 0.5, quadratic towards it on both sides (texels are 0.03 deg apart at the horizon).

// Zenith angle of the horizon seen from height h, and the angle beta below it to the nadir.
void horizon_angles(AtmosphereGpu a, float h, out float zenith_horizon, out float beta)
{
    float r = a.radii.x + h;
    float cos_beta = sqrt(h * (2.0 * a.radii.x + h)) / r;
    beta = acos(clamp(cos_beta, 0.0, 1.0));
    zenith_horizon = PI - beta;
}

float2 sky_view_uv(AtmosphereGpu a, float h, float cos_view_zenith, float cos_az, float2 size)
{
    float zh, beta;
    horizon_angles(a, h, zh, beta);
    float vz = acos(clamp(cos_view_zenith, -1.0, 1.0));
    float v = vz < zh ? 0.5 * (1.0 - sqrt(max(1.0 - vz / zh, 0.0)))
                      : 0.5 + 0.5 * sqrt(clamp((vz - zh) / beta, 0.0, 1.0));
    float u = sqrt(clamp(0.5 - 0.5 * cos_az, 0.0, 1.0));
    return float2(texel_from_unit(u, size.x), texel_from_unit(v, size.y));
}

// Texel -> (cos view zenith, cos azimuth from the sun); `ground` is true below the horizon.
void sky_view_params(AtmosphereGpu a, float h, float2 uv, float2 size, out float cos_view_zenith, out float cos_az, out bool ground)
{
    float u = unit_from_texel(uv.x, size.x);
    float v = unit_from_texel(uv.y, size.y);
    float zh, beta;
    horizon_angles(a, h, zh, beta);
    ground = v >= 0.5;
    float vz;
    if (!ground)
    {
        float c = 1.0 - 2.0 * v;
        vz = zh * (1.0 - c * c);
    }
    else
    {
        float c = 2.0 * v - 1.0;
        vz = zh + beta * c * c;
    }
    cos_view_zenith = cos(vz);
    cos_az = 1.0 - 2.0 * u * u;
}
