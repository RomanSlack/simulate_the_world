// Shared atmosphere model (include-only). Units: km and 1/km, so f32 keeps 0.5 m
// resolution at Earth radius. Mirrors src/model.rs (CPU, f64); keep the two in sync.
//
// Geometry: a sphere of radius `bottom` (the local ground under the camera, fitted per
// frame by the caller) and a top shell at `top`. Heights `h` are above that ground.
// Rayleigh and ozone profiles are defined above sea level (alt = h + ground_alt);
// aerosol is defined above the local ground (spec open question 6, decided in
// atmosphere-0002).

static const float PI = 3.14159265358979;

struct AtmosphereGpu
{
    float4 rayleigh;  // rgb: scattering at sea level (1/km); w: scale height (km)
    float4 mie_sca;   // rgb: scattering at the ground (1/km); w: scale height (km)
    float4 mie_ext;   // rgb: extinction at the ground (1/km); w: Henyey-Greenstein g
    float4 ozone;     // rgb: absorption at the peak (1/km); w: peak altitude above sea level (km)
    float4 albedo;    // rgb: ground albedo; w: ozone tent half width (km)
    float4 radii;     // x: bottom radius (km); y: top radius (km); z: ground altitude above sea level (km)
    uint4 steps;      // x: transmittance samples; y: multiscatter samples per ray
};

struct Medium
{
    float3 sca_ray;
    float3 sca_mie;
    float3 extinction;
};

Medium sample_medium(AtmosphereGpu a, float h)
{
    float alt = h + a.radii.z;
    float d_ray = exp(-alt / a.rayleigh.w);
    float d_mie = exp(-max(h, 0.0) / a.mie_sca.w);
    float d_oz = max(0.0, 1.0 - abs(alt - a.ozone.w) / a.albedo.w);
    Medium m;
    m.sca_ray = a.rayleigh.xyz * d_ray;
    m.sca_mie = a.mie_sca.xyz * d_mie;
    m.extinction = m.sca_ray + a.mie_ext.xyz * d_mie + a.ozone.xyz * d_oz;
    return m;
}

float3 extinction_at(AtmosphereGpu a, float h)
{
    return sample_medium(a, h).extinction;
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

// The transmittance LUT stores ln(optical depth) per channel in Rgba32Float (linear
// interpolation of ln(tau) is near exact for the exponential fall-off of grazing-ray
// optical depth with tangent height; experiments.jsonl, atmosphere-0003). Rgba32Float is
// not filterable without an extra device feature, so sampling is a manual bilinear fetch
// with full-precision weights.
float3 transmittance_from_lut(Texture2D<float4> lut, AtmosphereGpu a, float height, float mu)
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
    float3 ln_tau = lerp(lerp(a00, a10, f.x), lerp(a01, a11, f.x), f.y);
    return exp(-exp(ln_tau));
}

// ---- Multiple-scattering LUT parameterisation (Hillaire 2020): (cos sun zenith, height) ----

float2 multiscatter_uv(AtmosphereGpu a, float r, float mu_s, float2 size)
{
    float x = clamp(mu_s * 0.5 + 0.5, 0.0, 1.0);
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
