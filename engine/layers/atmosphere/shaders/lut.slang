// Pass `atmosphere.lut`: the transmittance LUT (512 x 128) and the multiple-scattering
// LUT (64 x 32 x 2 layers) of Hillaire 2020, recomputed only when AtmosphereParams change.

#include "atmosphere.slang"

[[vk::binding(0, 0)]] ConstantBuffer<AtmosphereGpu> atmo;

// ---- Transmittance: ln(optical depth) to the top of the atmosphere, Simpson rule ----

[[vk::binding(1, 0)]] [[vk::image_format("rgba32f")]] WTexture2D<float4> transmittance_out;

[shader("compute")]
[numthreads(8, 8, 1)]
void transmittance_main(uint3 id : SV_DispatchThreadID)
{
    uint w, h;
    transmittance_out.GetDimensions(w, h);
    if (id.x >= w || id.y >= h)
        return;
    float2 size = float2(w, h);
    float h0, rho, d, r_mu;
    transmittance_ray(atmo, (float2(id.xy) + 0.5) / size, size, h0, rho, d, r_mu);
    // Height along the ray from the tangent-point form: r(t)^2 - bottom^2 = q + (t + r mu)^2
    // with q = rho^2 - (r mu)^2, so no large squares are subtracted.
    float bot = atmo.radii.x;
    float q = rho * rho - r_mu * r_mu;
    // Composite Simpson. steps.x (even) intervals for paths of at least the ground
    // horizon length, proportionally fewer (at least 32) for shorter paths.
    uint n = clamp(2u * uint(ceil(0.5 * float(atmo.steps.x) * d / horizon_length(atmo))), 32u, atmo.steps.x);
    // Rays that only climb (r mu >= 0) have their densest air at the start: Simpson in u
    // with t = d u^3 puts the samples there. With the layered profile (atmosphere-0006) the
    // 2 km aerosol mixing layer is thinner than one uniform interval of a slant ray (5 km
    // at 59 deg from the zenith), which put the transmittance 2.8% off. Rays through a
    // tangent point stay uniform: height is flattest there.
    bool climb = r_mu >= 0.0;
    float3 tau = float3(0.0, 0.0, 0.0);
    // Aerosol density integral (km), for the delta-M transmittance (atmosphere-0009).
    float dens = 0.0;
    for (uint i = 0; i <= n; i++)
    {
        float u = float(i) / float(n);
        float t = climb ? d * u * u * u : d * u;
        float jac = climb ? 3.0 * d * u * u : d;
        float s = t + r_mu;
        float e = q + s * s;
        float hi = e / (sqrt(e + bot * bot) + bot);
        float wgt = (i == 0u || i == n) ? jac : ((i & 1u) != 0u ? 4.0 : 2.0) * jac;
        Medium m = sample_medium(atmo, hi);
        tau += wgt * m.extinction;
        dens += wgt * medium_densities(atmo, hi).y;
    }
    float du3 = 1.0 / (3.0 * float(n));
    transmittance_out.Store(id.xy, float4(log(max(tau * du3, float3(1e-12, 1e-12, 1e-12))), log(max(dens * du3, 1e-12))));
}

// ---- Multiple scattering (Hillaire 2020, section 5.5) ----
// One workgroup per texel; each of the 64 threads integrates one direction of a
// uniform 8 x 8 stratification of the sphere, then the group sums them.

[[vk::binding(1, 0)]] Texture2D<float4> transmittance_lut;
[[vk::binding(3, 0)]] [[vk::image_format("rgba16f")]] WTexture2DArray<float4> multiscatter_out;
[[vk::binding(4, 0)]] Texture2D<float4> mie_phase_lut;
[[vk::binding(5, 0)]] SamplerState phase_sampler;

groupshared float3 shared_l[64];
groupshared float3 shared_g[64];
groupshared float3 shared_f[64];

// Delta-M sun transmittance (atmosphere-0009), zero when the ground blocks the sun.
float3 sun_transmittance(float r, float mu_s)
{
    if (distance_to_ground(r, mu_s, atmo.radii.x) >= 0.0)
        return float3(0.0, 0.0, 0.0);
    return transmittance_dm_from_lut(transmittance_lut, atmo, r - atmo.radii.x, mu_s);
}

// Twilight correction of the scattering factor per channel, by the sun's elevation (deg) at the
// point: model.rs TWILIGHT_GAIN, which says where it comes from.
static const float4 TWILIGHT_GAIN[11] = {
    float4(-14.0, 12.5, 6, 3.5),
    float4(-12.0, 10.4, 4.7, 2.5),
    float4(-11.0, 9.2, 4.1, 2.15),
    float4(-10.0, 8.2, 3.6, 1.8),
    float4(-9.0, 7.6, 3.4, 1.7),
    float4(-8.0, 6.4, 2.9, 1.5),
    float4(-7.0, 3.6, 1.9, 1.15),
    float4(-6.0, 2.6, 1.35, 0.85),
    float4(-5.0, 2, 1.1, 0.8),
    float4(-3.0, 1.3, 1, 0.95),
    float4(-2.0, 1, 1, 1)
};

float3 twilight_gain(float mu_s)
{
    float el = degrees(asin(clamp(mu_s, -1.0, 1.0)));
    float3 g = log(TWILIGHT_GAIN[0].yzw);
    for (int i = 1; i < 11; i++)
        g = lerp(g, log(TWILIGHT_GAIN[i].yzw), saturate((el - TWILIGHT_GAIN[i - 1].x) / (TWILIGHT_GAIN[i].x - TWILIGHT_GAIN[i - 1].x)));
    return exp(g);
}

[shader("compute")]
[numthreads(64, 1, 1)]
void multiscatter_main(uint3 gid : SV_GroupID, uint3 tid : SV_GroupThreadID)
{
    uint w, h, layers;
    multiscatter_out.GetDimensions(w, h, layers);
    float2 size = float2(w, h);
    float2 uv = (float2(gid.xy) + 0.5) / size;
    float mu_s = ms_mu_from_unit(unit_from_texel(uv.x, size.x));
    float r = atmo.radii.x + unit_from_texel(uv.y, size.y) * (atmo.radii.y - atmo.radii.x);
    r = clamp(r, atmo.radii.x + 1e-3, atmo.radii.y - 1e-3);
    float3 sun = float3(sqrt(max(0.0, 1.0 - mu_s * mu_s)), 0.0, mu_s);

    // Direction of this thread: uniform in azimuth and in cos(theta).
    uint i = tid.x % 8, j = tid.x / 8;
    float phi = 2.0 * PI * (float(i) + 0.5) / 8.0;
    float cos_t = 1.0 - 2.0 * (float(j) + 0.5) / 8.0;
    float sin_t = sqrt(max(0.0, 1.0 - cos_t * cos_t));
    float3 dir = float3(sin_t * cos(phi), sin_t * sin(phi), cos_t);

    float mu = dir.z;
    float d_ground = distance_to_ground(r, mu, atmo.radii.x);
    float t_max = d_ground >= 0.0 ? d_ground : distance_to_top(atmo, r, mu);
    uint n = atmo.steps.y;
    float dt = t_max / float(n);
    float iso = 1.0 / (4.0 * PI);
    // First scattering of sunlight towards the texel with the real phase functions (4 pi
    // times), the aerosol peak inside 10 deg truncated: it stays in the beam (delta-M).
    // Hillaire's isotropic phase loses 20% of the second-order energy at low sun.
    float c_sun = dot(dir, sun);
    float s1_ray = 4.0 * PI * rayleigh_phase(c_sun);
    float3 s1_mie = c_sun < FORWARD_PEAK_COS ? 4.0 * PI * mie_phase_from_lut(mie_phase_lut, phase_sampler, c_sun) : float3(0.0, 0.0, 0.0);
    float3 fwd = atmo.misc.xyz;
    float3 L = float3(0.0, 0.0, 0.0);
    float3 G = float3(0.0, 0.0, 0.0);
    float3 f_ms = float3(0.0, 0.0, 0.0);
    float3 throughput = float3(1.0, 1.0, 1.0);
    float3 p0 = float3(0.0, 0.0, r);
    for (uint s = 0; s < n; s++)
    {
        float t = (float(s) + 0.5) * dt;
        float3 p = p0 + t * dir;
        float rp = length(p);
        Medium m = sample_medium(atmo, rp - atmo.radii.x);
        float3 sca = m.sca_ray + (1.0 - fwd) * m.sca_mie;
        float3 ext = max(m.extinction - fwd * m.sca_mie, float3(1e-9, 1e-9, 1e-9));
        float3 step_t = exp(-ext * dt);
        float mu_sp = dot(p, sun) / rp;
        float3 S = sun_transmittance(rp, mu_sp) * (s1_ray * m.sca_ray + s1_mie * m.sca_mie) * iso;
        float3 inv_ext = 1.0 / ext;
        L += throughput * (S - S * step_t) * inv_ext;
        f_ms += throughput * (sca - sca * step_t) * inv_ext;
        throughput *= step_t;
    }
    if (d_ground >= 0.0)
    {
        float3 pg = p0 + d_ground * dir;
        float3 n_g = normalize(pg);
        float mu_sg = dot(n_g, sun);
        // Ground at unit albedo: layer 1 is the albedo derivative (ADR 0016).
        G = throughput * sun_transmittance(atmo.radii.x, mu_sg) * saturate(mu_sg) / PI;
    }
    shared_l[tid.x] = L;
    shared_g[tid.x] = G;
    shared_f[tid.x] = f_ms;
    GroupMemoryBarrierWithGroupSync();
    for (uint stride = 32; stride > 0; stride /= 2)
    {
        if (tid.x < stride)
        {
            shared_l[tid.x] += shared_l[tid.x + stride];
            shared_g[tid.x] += shared_g[tid.x + stride];
            shared_f[tid.x] += shared_f[tid.x + stride];
        }
        GroupMemoryBarrierWithGroupSync();
    }
    if (tid.x == 0)
    {
        // Mean over the sphere times 4 pi solid angle, times the isotropic phase 1/(4 pi):
        // the two cancel, leaving the plain mean.
        // f_ms has no ground term, so psi is exactly linear in the albedo.
        float3 inv = twilight_gain(mu_s) / (1.0 - shared_f[0] / 64.0);
        multiscatter_out.Store(uint3(gid.xy, 0), float4(shared_l[0] / 64.0 * inv * MULTISCATTER_SCALE, 1.0));
        multiscatter_out.Store(uint3(gid.xy, 1), float4(shared_g[0] / 64.0 * inv * MULTISCATTER_SCALE, 1.0));
    }
}
