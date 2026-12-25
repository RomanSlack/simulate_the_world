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
// One workgroup per texel; each of the 64 threads integrates 4 of the 16 x 16 directions
// (half the sphere: the sky is symmetric about the sun's vertical plane), then the group
// sums them. Same quadrature as model.rs `ms_direction` and `ms_step`.
static const uint MS_DIRS = 16;
// The first pass is Hillaire's: 1 / (1 - f_ms) closes the orders after the second as if every
// point had the texel's own light. The passes after it read the previous psi along the ray
// (`prev_ms`), and the ground reflects skylight too. Between passes the LUT has a third layer,
// the sky's irradiance on a horizontal plane, and holds MS_SCRATCH_SCALE times the values, to
// keep deep twilight above the half-float steps.
static const float MS_SCRATCH_SCALE = 8192.0;

[[vk::binding(1, 0)]] Texture2D<float4> transmittance_lut;
[[vk::binding(3, 0)]] [[vk::image_format("rgba16f")]] WTexture2DArray<float4> multiscatter_out;
[[vk::binding(4, 0)]] Texture2D<float4> mie_phase_lut;
[[vk::binding(5, 0)]] SamplerState phase_sampler;
[[vk::binding(6, 0)]] Texture2DArray<float4> prev_ms; // not read in the first pass
[[vk::binding(7, 0)]] ConstantBuffer<uint4> ms_pass; // x: 1 in the first pass; y: 1 in the last

groupshared float3 shared_l[64];
groupshared float3 shared_g[64];
groupshared float3 shared_f[64];
groupshared float3 shared_e[64];

// Delta-M sun transmittance (atmosphere-0009), zero when the ground blocks the sun.
float3 sun_transmittance(float r, float mu_s)
{
    if (distance_to_ground(r, mu_s, atmo.radii.x) >= 0.0)
        return float3(0.0, 0.0, 0.0);
    return transmittance_dm_from_lut(transmittance_lut, atmo, r - atmo.radii.x, mu_s);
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

    // Elevations crowd quadratically towards the texel's own horizon, half of them above it:
    // that is where the light is at low sun (8 uniform bands read 38% low at sun -5 to -9 deg).
    float h_km = r - atmo.radii.x;
    float horizon = -sqrt(h_km * (r + atmo.radii.x)) / r;
    uint n = atmo.steps.y;
    float iso = 1.0 / (4.0 * PI);
    float3 fwd = atmo.misc.xyz;
    float3 p0 = float3(0.0, 0.0, r);
    float3 L = float3(0.0, 0.0, 0.0);
    float3 G = float3(0.0, 0.0, 0.0);
    float3 f_ms = float3(0.0, 0.0, 0.0);
    float3 E = float3(0.0, 0.0, 0.0);
    bool seed = ms_pass.x != 0;
    for (uint q = 0; q < MS_DIRS * MS_DIRS / 64; q++)
    {
        uint k = tid.x * (MS_DIRS * MS_DIRS / 64) + q;
        float phi = PI * (float(k % MS_DIRS) + 0.5) / float(MS_DIRS);
        float x = 2.0 * (float(k / MS_DIRS) + 0.5) / float(MS_DIRS) - 1.0;
        float span = (x < 0.0 ? 1.0 : -1.0) - horizon;
        float mu = horizon + span * x * x;
        float sin_t = sqrt(max(0.0, 1.0 - mu * mu));
        float3 dir = float3(sin_t * cos(phi), sin_t * sin(phi), mu);

        float d_ground = distance_to_ground(r, mu, atmo.radii.x);
        float t_max = d_ground >= 0.0 ? d_ground : distance_to_top(atmo, r, mu);
        // First scattering of sunlight towards the texel with the real phase functions (4 pi
        // times), the aerosol peak inside 10 deg truncated: it stays in the beam (delta-M).
        // Hillaire's isotropic phase loses 20% of the second-order energy at low sun.
        float c_sun = dot(dir, sun);
        float s1_ray = 4.0 * PI * rayleigh_phase(c_sun);
        float3 s1_mie = c_sun < FORWARD_PEAK_COS ? 4.0 * PI * mie_phase_from_lut(mie_phase_lut, phase_sampler, c_sun) : float3(0.0, 0.0, 0.0);
        float w_dir = 2.0 * abs(x) * abs(span);
        float3 throughput = float3(w_dir, w_dir, w_dir);
        float t0 = 0.0;
        for (uint s = 0; s < n; s++)
        {
            // Steps crowd at the dense end: the start of a climbing ray, the end of one that
            // meets the ground. Uniform through a tangent point.
            float f = (float(s) + 1.0) / float(n);
            float t1 = t_max * (d_ground >= 0.0 ? 1.0 - (1.0 - f) * (1.0 - f) : (mu >= 0.0 ? f * f : f));
            float dt = t1 - t0;
            float3 p = p0 + 0.5 * (t0 + t1) * dir;
            t0 = t1;
            float rp = length(p);
            Medium m = sample_medium(atmo, rp - atmo.radii.x);
            float3 sca = m.sca_ray + (1.0 - fwd) * m.sca_mie;
            float3 ext = max(m.extinction - fwd * m.sca_mie, float3(1e-9, 1e-9, 1e-9));
            float3 step_t = exp(-ext * dt);
            float mu_sp = dot(p, sun) / rp;
            float3 S = sun_transmittance(rp, mu_sp) * (s1_ray * m.sca_ray + s1_mie * m.sca_mie) * iso;
            float3 a = throughput * (1.0 - step_t) / ext;
            if (!seed)
            {
                float2 puv = multiscatter_uv(atmo, rp, mu_sp, size);
                float air = diffuse_air(dot(p, dir) / rp, mu_sp, c_sun);
                S += (m.sca_ray * air + (1.0 - fwd) * m.sca_mie) * prev_ms.SampleLevel(phase_sampler, float3(puv, 0.0), 0.0).rgb / MS_SCRATCH_SCALE;
                G += a * sca * prev_ms.SampleLevel(phase_sampler, float3(puv, 1.0), 0.0).rgb / MS_SCRATCH_SCALE;
            }
            L += a * S;
            E += a * S * max(mu, 0.0);
            f_ms += a * sca;
            throughput *= step_t;
        }
        if (d_ground >= 0.0)
        {
            float3 pg = p0 + d_ground * dir;
            float3 n_g = normalize(pg);
            float mu_sg = dot(n_g, sun);
            // Ground at unit albedo: layer 1 is the albedo derivative (ADR 0016).
            float3 e = sun_transmittance(atmo.radii.x, mu_sg) * saturate(mu_sg);
            if (!seed)
                e += prev_ms.SampleLevel(phase_sampler, float3(multiscatter_uv(atmo, atmo.radii.x, mu_sg, size), 2.0), 0.0).rgb / MS_SCRATCH_SCALE;
            G += throughput * e / PI;
        }
    }
    shared_l[tid.x] = L;
    shared_g[tid.x] = G;
    shared_f[tid.x] = f_ms;
    shared_e[tid.x] = E;
    GroupMemoryBarrierWithGroupSync();
    for (uint stride = 32; stride > 0; stride /= 2)
    {
        if (tid.x < stride)
        {
            shared_l[tid.x] += shared_l[tid.x + stride];
            shared_g[tid.x] += shared_g[tid.x + stride];
            shared_f[tid.x] += shared_f[tid.x + stride];
            shared_e[tid.x] += shared_e[tid.x + stride];
        }
        GroupMemoryBarrierWithGroupSync();
    }
    if (tid.x == 0)
    {
        // Mean over the sphere times 4 pi solid angle, times the isotropic phase 1/(4 pi):
        // the two cancel, leaving the plain mean.
        // f_ms has no ground term, so psi is exactly linear in the albedo.
        float nd = float(MS_DIRS * MS_DIRS);
        float3 k = seed ? 1.0 / (nd - shared_f[0]) : float3(1.0, 1.0, 1.0) / nd;
        bool scratch = ms_pass.y == 0;
        k *= scratch ? MS_SCRATCH_SCALE : MULTISCATTER_SCALE;
        multiscatter_out.Store(uint3(gid.xy, 0), float4(shared_l[0] * k, 1.0));
        multiscatter_out.Store(uint3(gid.xy, 1), float4(shared_g[0] * k, 1.0));
        if (scratch)
            multiscatter_out.Store(uint3(gid.xy, 2), float4(shared_e[0] * (4.0 * PI / nd * MS_SCRATCH_SCALE), 1.0));
    }
}
