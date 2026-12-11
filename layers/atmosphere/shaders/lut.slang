// Pass `atmosphere.lut`: the transmittance LUT (256 x 64) and the multiple-scattering
// LUT (32 x 32) of Hillaire 2020, recomputed only when AtmosphereParams change.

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
    float dt = d / float(n);
    float3 tau = extinction_at(atmo, h0) + extinction_at(atmo, atmo.radii.y - bot);
    for (uint i = 1; i < n; i++)
    {
        float s = dt * float(i) + r_mu;
        float e = q + s * s;
        float hi = e / (sqrt(e + bot * bot) + bot);
        tau += ((i & 1u) != 0u ? 4.0 : 2.0) * extinction_at(atmo, hi);
    }
    transmittance_out.Store(id.xy, float4(log(max(tau * (dt / 3.0), float3(1e-12, 1e-12, 1e-12))), 1.0));
}

// ---- Multiple scattering (Hillaire 2020, section 5.5) ----
// One workgroup per texel; each of the 64 threads integrates one direction of a
// uniform 8 x 8 stratification of the sphere, then the group sums them.

[[vk::binding(1, 0)]] Texture2D<float4> transmittance_lut;
[[vk::binding(3, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> multiscatter_out;

groupshared float3 shared_l[64];
groupshared float3 shared_f[64];

float3 sun_transmittance(float r, float mu_s)
{
    if (distance_to_ground(r, mu_s, atmo.radii.x) >= 0.0)
        return float3(0.0, 0.0, 0.0);
    return transmittance_from_lut(transmittance_lut, atmo, r - atmo.radii.x, mu_s);
}

[shader("compute")]
[numthreads(64, 1, 1)]
void multiscatter_main(uint3 gid : SV_GroupID, uint3 tid : SV_GroupThreadID)
{
    uint w, h;
    multiscatter_out.GetDimensions(w, h);
    float2 size = float2(w, h);
    float2 uv = (float2(gid.xy) + 0.5) / size;
    float mu_s = unit_from_texel(uv.x, size.x) * 2.0 - 1.0;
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
    float3 L = float3(0.0, 0.0, 0.0);
    float3 f_ms = float3(0.0, 0.0, 0.0);
    float3 throughput = float3(1.0, 1.0, 1.0);
    float3 p0 = float3(0.0, 0.0, r);
    for (uint s = 0; s < n; s++)
    {
        float t = (float(s) + 0.5) * dt;
        float3 p = p0 + t * dir;
        float rp = length(p);
        Medium m = sample_medium(atmo, rp - atmo.radii.x);
        float3 sca = m.sca_ray + m.sca_mie;
        float3 step_t = exp(-m.extinction * dt);
        float mu_sp = dot(p, sun) / rp;
        float3 S = sun_transmittance(rp, mu_sp) * sca * iso;
        float3 inv_ext = 1.0 / max(m.extinction, float3(1e-9, 1e-9, 1e-9));
        L += throughput * (S - S * step_t) * inv_ext;
        f_ms += throughput * (sca - sca * step_t) * inv_ext;
        throughput *= step_t;
    }
    if (d_ground >= 0.0)
    {
        float3 pg = p0 + d_ground * dir;
        float3 n_g = normalize(pg);
        float mu_sg = dot(n_g, sun);
        L += throughput * sun_transmittance(atmo.radii.x, mu_sg) * saturate(mu_sg) * atmo.albedo.rgb / PI;
    }
    shared_l[tid.x] = L;
    shared_f[tid.x] = f_ms;
    GroupMemoryBarrierWithGroupSync();
    for (uint stride = 32; stride > 0; stride /= 2)
    {
        if (tid.x < stride)
        {
            shared_l[tid.x] += shared_l[tid.x + stride];
            shared_f[tid.x] += shared_f[tid.x + stride];
        }
        GroupMemoryBarrierWithGroupSync();
    }
    if (tid.x == 0)
    {
        // Mean over the sphere times 4 pi solid angle, times the isotropic phase 1/(4 pi):
        // the two cancel, leaving the plain mean.
        float3 l2 = shared_l[0] / 64.0;
        float3 f = shared_f[0] / 64.0;
        float3 psi = l2 / (1.0 - f);
        multiscatter_out.Store(gid.xy, float4(psi, 1.0));
    }
}
