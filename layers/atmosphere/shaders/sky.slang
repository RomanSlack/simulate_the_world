// Passes `atmosphere.sky` (sky-view LUT, every frame) and `atmosphere.composite` (sky
// pixels into color.hdr), plus a probe kernel for the bench. Mirrors
// src/model.rs::sky_radiance_parts.
//
// The sky-view LUT has two layers (Rgba16Float, 192 x 108 each), both already multiplied
// by the top-of-atmosphere solar irradiance and by `lut_scale` (the frame's pre_exposure,
// which keeps twilight values out of the f16 subnormal range):
//   layer 0: Rayleigh single scattering (with its phase), multiple scattering, sunlit ground
//   layer 1: aerosol single scattering without its phase function
// The aerosol phase is applied per pixel from `atmosphere.mie_phase_lut`. Sunlight comes
// from infinity, so its scattering angle is constant along each view ray and the
// factorisation is exact; the sharp diffraction peak of real aerosol (11x a single
// Henyey-Greenstein lobe at 0 deg) then costs no LUT resolution.

#include "atmosphere.slang"

struct SkyFrame
{
    float4x4 inv_view_proj; // clip -> camera-relative world (rotation only), column-major
    float4 up;              // xyz: unit up at the camera; w: camera height above the local ground (km)
    float4 east;            // xyz: unit horizontal direction towards the sun's azimuth
    float4 north;           // xyz: cross(up, east)
    float4 sun;             // xyz: unit direction to the sun; w: cos sun zenith
    float4 solar;           // rgb: TOA solar irradiance (W m^-2) times lut_scale; w: lut_scale
    float4 albedo;          // rgb: regional mean ground albedo (ADR 0016)
    uint4 size;             // xy: render size; z: sky-view ray samples
};

[[vk::binding(0, 0)]] ConstantBuffer<AtmosphereGpu> atmo;
[[vk::binding(1, 0)]] Texture2D<float4> transmittance_lut;
[[vk::binding(2, 0)]] Texture2DArray<float4> multiscatter_lut;
[[vk::binding(3, 0)]] SamplerState lut_sampler;
[[vk::binding(4, 0)]] ConstantBuffer<SkyFrame> frame;
[[vk::binding(5, 0)]] [[vk::image_format("rgba16f")]] WTexture2DArray<float4> sky_view_out;
[[vk::binding(6, 0)]] Texture2DArray<float4> sky_view_lut;
[[vk::binding(7, 0)]] Texture2D<float4> mie_phase_lut;
[[vk::binding(8, 0)]] Texture2D<float> depth;
[[vk::binding(9, 0)]] StructuredBuffer<float4> probe_dirs;
[[vk::binding(10, 0)]] RWStructuredBuffer<float4> probe_out;

float3 sun_transmittance_h(float h, float mu_s)
{
    float d;
    if (ground_hit_h(atmo, h, mu_s, d))
        return float3(0.0, 0.0, 0.0);
    return transmittance_from_lut(transmittance_lut, atmo, h, mu_s);
}

// Delta-M version for sunlight that is scattered into the view (atmosphere-0009).
float3 sun_transmittance_dm_h(float h, float mu_s)
{
    float d;
    if (ground_hit_h(atmo, h, mu_s, d))
        return float3(0.0, 0.0, 0.0);
    return transmittance_dm_from_lut(transmittance_lut, atmo, h, mu_s);
}

// Multiple-scattering factor for the frame's ground albedo: layer 0 + albedo x layer 1.
float3 multiscatter_h(float h, float mu_s)
{
    uint w, hh, layers;
    multiscatter_lut.GetDimensions(w, hh, layers);
    float2 uv = multiscatter_uv(atmo, atmo.radii.x + h, mu_s, float2(w, hh));
    float3 a = multiscatter_lut.SampleLevel(lut_sampler, float3(uv, 0.0), 0.0).rgb;
    float3 b = multiscatter_lut.SampleLevel(lut_sampler, float3(uv, 1.0), 0.0).rgb;
    return a + frame.albedo.rgb * b;
}

// ---- atmosphere.sky: the sky-view LUT ----

[shader("compute")]
[numthreads(8, 8, 1)]
void sky_view_main(uint3 id : SV_DispatchThreadID)
{
    uint w, hh, layers;
    sky_view_out.GetDimensions(w, hh, layers);
    if (id.x >= w || id.y >= hh)
        return;
    float2 size = float2(w, hh);
    float h = frame.up.w;
    float r = atmo.radii.x + h;
    float cos_vz, cos_az;
    bool ground;
    sky_view_params(atmo, h, (float2(id.xy) + 0.5) / size, size, cos_vz, cos_az, ground);
    // Local frame: z up, the sun in the x-z plane.
    float sin_vz = sqrt(max(0.0, 1.0 - cos_vz * cos_vz));
    float3 dir = float3(sin_vz * cos_az, sin_vz * sqrt(max(0.0, 1.0 - cos_az * cos_az)), cos_vz);
    float mu_s0 = frame.sun.w;
    float3 sun = float3(sqrt(max(0.0, 1.0 - mu_s0 * mu_s0)), 0.0, mu_s0);
    float r_mu = r * cos_vz;
    float d_ground;
    ground_hit_h(atmo, h, cos_vz, d_ground);
    float t_max = ground ? d_ground : distance_to_top_h(atmo, h, cos_vz);
    float nu = dot(dir, sun);
    float ph_r = rayleigh_phase(nu);

    float3 rest = float3(0.0, 0.0, 0.0);
    float3 mie = float3(0.0, 0.0, 0.0);
    float3 thr = float3(1.0, 1.0, 1.0);
    float3 thr_dm = float3(1.0, 1.0, 1.0);
    float3 fwd = atmo.misc.xyz;
    uint n = frame.size.z;
    float t_prev = 0.0;
    for (uint s = 0; s < n; s++)
    {
        // Quadratic spacing: dense near the camera, where the air is densest.
        float f = (float(s) + 1.0) / float(n);
        float t1 = t_max * f * f;
        float dt = t1 - t_prev;
        float t = t_prev + 0.5 * dt;
        t_prev = t1;
        float rho2 = rho2_along(atmo, h, r_mu, t);
        float hs = height_from_rho2(atmo, rho2);
        float rs = atmo.radii.x + hs;
        float mu_s = (r * mu_s0 + t * nu) / rs;
        Medium m = sample_medium(atmo, hs);
        // Delta-M with the TMS correction (atmosphere-0009): the aerosol forward fraction
        // leaves the extinction of the view ray and the sun path; single scattering keeps
        // the full phase. `thr` (true extinction) only carries the ground.
        float3 ts = sun_transmittance_dm_h(hs, mu_s);
        float3 ms = multiscatter_h(hs, mu_s);
        float3 ext_dm = max(m.extinction - fwd * m.sca_mie, float3(1e-9, 1e-9, 1e-9));
        float3 st_dm = exp(-ext_dm * dt);
        float3 wgt = thr_dm * (1.0 - st_dm) / ext_dm;
        rest += wgt * (ts * m.sca_ray * ph_r + ms * (m.sca_ray + (1.0 - fwd) * m.sca_mie));
        mie += wgt * ts * m.sca_mie;
        thr *= exp(-m.extinction * dt);
        thr_dm *= st_dm;
    }
    if (ground)
    {
        float3 pg = float3(0.0, 0.0, r) + d_ground * dir;
        float mu_sg = dot(normalize(pg), sun);
        rest += thr * sun_transmittance_h(0.0, mu_sg) * saturate(mu_sg) * frame.albedo.rgb / PI;
    }
    sky_view_out.Store(uint3(id.xy, 0), float4(rest * frame.solar.rgb, 1.0));
    sky_view_out.Store(uint3(id.xy, 1), float4(mie * frame.solar.rgb, 1.0));
}

// ---- sky_radiance(view_dir): shared lookup ----

// Radiance arriving from `dir` (unit, camera-relative world frame) times lut_scale.
float3 sky_radiance_scaled(float3 dir)
{
    float3 l = float3(dot(dir, frame.east.xyz), dot(dir, frame.north.xyz), dot(dir, frame.up.xyz));
    float horiz = length(l.xy);
    float cos_az = horiz > 1e-6 ? l.x / horiz : 1.0;
    uint w, hh, layers;
    sky_view_lut.GetDimensions(w, hh, layers);
    float2 uv = sky_view_uv(atmo, frame.up.w, l.z, cos_az, float2(w, hh));
    float3 a = sky_view_lut.SampleLevel(lut_sampler, float3(uv, 0.0), 0.0).rgb;
    float3 b = sky_view_lut.SampleLevel(lut_sampler, float3(uv, 1.0), 0.0).rgb;
    return a + mie_phase_from_lut(mie_phase_lut, lut_sampler, dot(dir, frame.sun.xyz)) * b;
}

// Radiance (W m^-2 sr^-1 per Rec.709 channel) arriving from `dir`.
float3 sky_radiance(float3 dir)
{
    return sky_radiance_scaled(dir) / frame.solar.w;
}

// ---- atmosphere.composite: sky pixels ----

struct VsOut
{
    float4 pos : SV_Position;
};

[shader("vertex")]
VsOut composite_vs(uint vid : SV_VulkanVertexID)
{
    // One triangle covering the screen.
    float2 p = float2(float((vid << 1) & 2u), float(vid & 2u));
    VsOut o;
    o.pos = float4(p * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

[shader("fragment")]
float4 composite_fs(VsOut i) : SV_Target0
{
    int2 px = int2(i.pos.xy);
    // Reversed Z: 0 is infinitely far, i.e. nothing was drawn. Geometry pixels are left
    // to aerial perspective (atmosphere-0005).
    if (depth.Load(int3(px, 0)) > 0.0)
        discard;
    float2 ndc = float2((i.pos.x / float(frame.size.x)) * 2.0 - 1.0, 1.0 - (i.pos.y / float(frame.size.y)) * 2.0);
    float4 wp = mul(frame.inv_view_proj, float4(ndc, 1.0, 1.0));
    float3 dir = normalize(wp.xyz / wp.w);
    // The LUT already carries lut_scale == pre_exposure: this is color.hdr's unit.
    return float4(sky_radiance_scaled(dir), 1.0);
}

// ---- Probe: sky_radiance at given directions (bench and tests) ----

[shader("compute")]
[numthreads(64, 1, 1)]
void probe_sky_main(uint3 id : SV_DispatchThreadID)
{
    uint n, stride;
    probe_dirs.GetDimensions(n, stride);
    if (id.x >= n)
        return;
    probe_out[id.x] = float4(sky_radiance(normalize(probe_dirs[id.x].xyz)), 1.0);
}
