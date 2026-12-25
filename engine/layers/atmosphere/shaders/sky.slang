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

#include "atmosphere_frame.slang"

// Pass-private bindings (the shared ones, 0 to 4, 6, 7 and 11, are in atmosphere_frame.slang).
[[vk::binding(5, 0)]] [[vk::image_format("rgba16f")]] WTexture2DArray<float4> sky_view_out;
[[vk::binding(8, 0)]] Texture2D<float> depth;
[[vk::binding(9, 0)]] StructuredBuffer<float4> probe_dirs;
[[vk::binding(10, 0)]] RWStructuredBuffer<float4> probe_out;
// Per-workgroup SH9 partial sums of the sky-view LUT (9 float4 per 8 x 8 group), summed by
// sky_sh9.slang into atmosphere.sky_sh9.
[[vk::binding(14, 0)]] RWStructuredBuffer<float4> sh_partials;
// Froxel volumes written by ap_volume_main (atmosphere-0005).
[[vk::binding(15, 0)]] [[vk::image_format("rgba16f")]] WTexture3D<float4> ap_inscatter_out;
[[vk::binding(16, 0)]] [[vk::image_format("rgba16f")]] WTexture3D<float4> ap_transmittance_out;

// Rest (Rayleigh single scattering, multiple scattering, ground) and aerosol single
// scattering without its phase, both per unit TOA irradiance, for sky-view texel `id`.
void sky_view_texel(uint2 id, uint w, uint hh, float mu_s0, out float3 rest, out float3 mie)
{
    float2 size = float2(w, hh);
    float h = atmo_frame.up.w;
    float r = atmo.radii.x + h;
    float cos_vz, cos_az;
    bool ground;
    sky_view_params(atmo, h, (float2(id.xy) + 0.5) / size, size, cos_vz, cos_az, ground);
    // Local frame: z up, the sun in the x-z plane.
    float sin_vz = sqrt(max(0.0, 1.0 - cos_vz * cos_vz));
    float3 dir = float3(sin_vz * cos_az, sin_vz * sqrt(max(0.0, 1.0 - cos_az * cos_az)), cos_vz);
    float3 sun = float3(sqrt(max(0.0, 1.0 - mu_s0 * mu_s0)), 0.0, mu_s0);
    float r_mu = r * cos_vz;
    float d_ground;
    ground_hit_h(atmo, h, cos_vz, d_ground);
    float t_max = ground ? d_ground : distance_to_top_h(atmo, h, cos_vz);
    float nu = dot(dir, sun);
    float ph_r = rayleigh_phase(nu);

    rest = float3(0.0, 0.0, 0.0);
    mie = float3(0.0, 0.0, 0.0);
    float3 thr = float3(1.0, 1.0, 1.0);
    float3 thr_dm = float3(1.0, 1.0, 1.0);
    float3 fwd = atmo.misc.xyz;
    uint n = atmo_frame.size.z;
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
        rest += thr * sun_transmittance_h(0.0, mu_sg) * saturate(mu_sg) * atmo_frame.albedo.rgb / PI;
    }
}

// View zenith angle at unit coordinate v of the sky-view LUT (inverse of sky_view_uv).
float sky_view_zenith(float zh, float beta, float v)
{
    if (v < 0.5)
    {
        float c = 1.0 - 2.0 * v;
        return zh * (1.0 - c * c);
    }
    float c = 2.0 * v - 1.0;
    return zh + beta * c * c;
}

// SH9 contribution of sky-view texel `id` and its mirror image across the sun's vertical
// plane (the LUT holds azimuths 0 to 180 deg of a symmetric sky). The cell is the texel's
// footprint between the midpoints to its neighbours, so the cells tile the sphere exactly
// (solid angles sum to 4 pi). The aerosol phase is integrated over 4 x 4 sub-cells (it is
// sharp near the sun; the LUT layers are smooth); the SH basis is taken at the cell centre.
// Inputs per unit TOA irradiance; `scale` = TOA irradiance (physical units).
void sky_sh_cell(uint2 id, uint w, uint hh, float3 rest, float3 mie, float3 scale, float mu_s0, float3 east, float3 north, inout float3 sh[9])
{
    float zh, beta;
    horizon_angles(atmo, atmo_frame.up.w, zh, beta);
    float u0 = max((float(id.x) - 0.5) / float(w - 1), 0.0);
    float u1 = min((float(id.x) + 0.5) / float(w - 1), 1.0);
    float v0 = max((float(id.y) - 0.5) / float(hh - 1), 0.0);
    float v1 = min((float(id.y) + 0.5) / float(hh - 1), 1.0);
    float sin_s = sqrt(max(0.0, 1.0 - mu_s0 * mu_s0));
    static const int S = 4;
    float az[S + 1];
    float cz[S + 1];
    [ForceUnroll]
    for (int k = 0; k <= S; k++)
    {
        float u = lerp(u0, u1, float(k) / float(S));
        az[k] = acos(clamp(1.0 - 2.0 * u * u, -1.0, 1.0));
        cz[k] = cos(sky_view_zenith(zh, beta, lerp(v0, v1, float(k) / float(S))));
    }
    float omega = 0.0;
    float3 ph = float3(0.0, 0.0, 0.0);
    for (int a = 0; a < S; a++)
    {
        float azm = 0.5 * (az[a] + az[a + 1]);
        for (int b = 0; b < S; b++)
        {
            float d_omega = (cz[b] - cz[b + 1]) * (az[a + 1] - az[a]);
            float czm = 0.5 * (cz[b] + cz[b + 1]);
            float cos_t = sqrt(max(0.0, 1.0 - czm * czm)) * cos(azm) * sin_s + czm * mu_s0;
            ph += mie_phase_from_lut(atmo_mie_phase_lut, atmo_sampler, cos_t) * d_omega;
            omega += d_omega;
        }
    }
    float3 l_int = (rest * omega + mie * ph) * scale;
    float czc = 0.5 * (cz[0] + cz[S]);
    float azc = 0.5 * (az[0] + az[S]);
    float szc = sqrt(max(0.0, 1.0 - czc * czc));
    float3 hor = east * (szc * cos(azc)) + atmo_frame.up.xyz * czc;
    float3 side = north * (szc * sin(azc));
    float b1[9];
    float b2[9];
    sh9_basis(hor + side, b1);
    sh9_basis(hor - side, b2);
    [ForceUnroll]
    for (int i = 0; i < 9; i++)
        sh[i] += l_int * (b1[i] + b2[i]);
}

groupshared float3 gs_sh[9][64];

// ---- atmosphere.sky: the sky-view LUT, and per-workgroup SH9 sums of it ----

[shader("compute")]
[numthreads(8, 8, 1)]
void sky_view_main(uint3 id : SV_DispatchThreadID, uint3 gid : SV_GroupID, uint gi : SV_GroupIndex)
{
    uint w, hh, layers;
    sky_view_out.GetDimensions(w, hh, layers);
    bool want_sh = atmo_frame.size.w != 0;
    float3 sh[9];
    [ForceUnroll]
    for (int k = 0; k < 9; k++)
        sh[k] = float3(0.0, 0.0, 0.0);
    if (id.x < w && id.y < hh)
    {
        float3 rest, mie;
        sky_view_texel(id.xy, w, hh, atmo_frame.sun.w, rest, mie);
        sky_view_out.Store(uint3(id.xy, 0), float4(rest * atmo_frame.solar.rgb, 1.0));
        sky_view_out.Store(uint3(id.xy, 1), float4(mie * atmo_frame.solar.rgb, 1.0));
        if (want_sh)
            sky_sh_cell(id.xy, w, hh, rest, mie, atmo_frame.solar.rgb / atmo_frame.solar.w, atmo_frame.sun.w, atmo_frame.east.xyz, atmo_frame.north.xyz, sh);
        if (atmo_frame.twilightLight.w > 0.)
        {
            float3 light = atmo_frame.twilightLight.rgb;
            float mu = atmo_frame.twilightDir.w;
            sky_view_texel(id.xy,w,hh,mu,rest,mie);
            sky_view_out.Store(uint3(id.xy,2),float4(rest*light,1.));
            sky_view_out.Store(uint3(id.xy,3),float4(mie*light,1.));
            if (want_sh)
                sky_sh_cell(id.xy,w,hh,rest,mie,light/atmo_frame.solar.w,mu,atmo_frame.twilightEast.xyz,atmo_frame.twilightNorth.xyz,sh);
        }
    }
    if (!want_sh)
        return;
    [ForceUnroll]
    for (int k = 0; k < 9; k++)
        gs_sh[k][gi] = sh[k];
    GroupMemoryBarrierWithGroupSync();
    for (uint stride = 32; stride > 0; stride >>= 1)
    {
        if (gi < stride)
        {
            [ForceUnroll]
            for (int k = 0; k < 9; k++)
                gs_sh[k][gi] += gs_sh[k][gi + stride];
        }
        GroupMemoryBarrierWithGroupSync();
    }
    if (gi < 9)
        sh_partials[(gid.y * ((w + 7) / 8) + gid.x) * 9 + gi] = float4(gs_sh[gi][0], 0.0);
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

// Pixel -> (direction, distance in km; 0 for sky pixels). Reversed Z: depth 0 is
// infinitely far, i.e. nothing was drawn.
float3 pixel_dir(float2 pos, float z, out float d_km)
{
    float2 ndc = float2((pos.x / float(atmo_frame.size.x)) * 2.0 - 1.0, 1.0 - (pos.y / float(atmo_frame.size.y)) * 2.0);
    float4 wp = mul(atmo_frame.inv_view_proj, float4(ndc, z > 0.0 ? z : 1.0, 1.0));
    float3 p = wp.xyz / wp.w;
    d_km = z > 0.0 ? length(p) * 1e-3 : 0.0;
    return normalize(p);
}

// Draw 1 of atmosphere.composite, blend dst x src: geometry pixels times the aerial
// transmittance (per channel), sky pixels times 0.
[shader("fragment")]
float4 composite_mul_fs(VsOut i) : SV_Target0
{
    float z = depth.Load(int3(int2(i.pos.xy), 0));
    if (z <= 0.0)
        return float4(0.0, 0.0, 0.0, 1.0);
    float d_km;
    float3 dir = pixel_dir(i.pos.xy, z, d_km);
    return float4(aerial_transmittance(dir, d_km), 1.0);
}

// Draw 2 of atmosphere.composite, blend dst + src: the in-scattered light of geometry
// pixels, the sky radiance of sky pixels. Both carry lut_scale == pre_exposure, which is
// color.hdr's unit.
[shader("fragment")]
float4 composite_add_fs(VsOut i) : SV_Target0
{
    float z = depth.Load(int3(int2(i.pos.xy), 0));
    float d_km;
    float3 dir = pixel_dir(i.pos.xy, z, d_km);
    if (z <= 0.0)
        return float4(sky_radiance_scaled(dir), 0.0);
    float2 uv = i.pos.xy / float2(atmo_frame.size.xy);
    float3 light = aerial_inscatter_scaled(uv, dir, d_km);
    float mu = dot(dir, atmo_frame.sun.xyz);
    float2 source = float2(atmo_frame.east.w, atmo_frame.north.w);
    if (mu > FORWARD_PEAK_COS && all(source > 0.0) && all(source < 1.0))
    {
        // The atmosphere march has no terrain. Estimate how much of the
        // foreground column is in shadow along the ray toward the key.
        // At screen fraction t toward infinity reversed depth is z*(1-t)
        // for the endpoint, or z*(1-t)/f for sample distance fraction f.
        float shadow = 0.0;
        [unroll] for (int j = 1; j <= 4; j++)
        {
            float t = float(j) * .24;
            int2 px = int2(lerp(uv, source, t) * float2(atmo_frame.size.xy));
            float blocker = depth.Load(int3(px, 0));
            shadow = max(shadow, saturate(1.0 - z * (1.0 - t) / max(blocker, 1e-15)));
        }
        // Preserve the diffuse pedestal of the Mie phase function. Fade
        // the estimate out before its screen-space evidence disappears.
        float3 peak = mie_phase_from_lut(atmo_mie_phase_lut, atmo_sampler, mu);
        float3 base = mie_phase_from_lut(atmo_mie_phase_lut, atmo_sampler, FORWARD_PEAK_COS);
        float2 edge = min(source, 1.0 - source);
        light *= 1.0 - shadow * smoothstep(0.0, .04, min(edge.x,edge.y)) * saturate(1.0 - base / max(peak, .00001));
    }
    return float4(light, 0.0);
}

// ---- atmosphere.sky, third dispatch: the aerial-perspective froxels ----

// One group per froxel column (32 x 32), one thread per slice: each integrates its own 4
// samples, then the slices in front attenuate it. The same sums as one march down the column,
// without its chain of 128 dependent samples.
groupshared float3 ap_l[32];
groupshared float3 ap_mie[32];
groupshared float3 ap_thr[32];
groupshared float3 ap_thr_dm[32];

[shader("compute")]
[numthreads(32, 1, 1)]
void ap_volume_main(uint3 gid : SV_GroupID, uint k : SV_GroupIndex)
{
    float2 uv = (float2(gid.xy) + 0.5) / AP_SLICES;
    float4 wp = mul(atmo_frame.inv_view_proj, float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 1.0, 1.0));
    float3 dir = normalize(wp.xyz / wp.w);
    float3 l = float3(0.0, 0.0, 0.0);
    float3 mie = float3(0.0, 0.0, 0.0);
    float3 thr = float3(1.0, 1.0, 1.0);
    float3 thr_dm = float3(1.0, 1.0, 1.0);
    float2 f = float2(float(k), float(k) + 1.0) / AP_SLICES;
    float2 t = AP_RANGE_KM * f * f;
    ap_integrate_parts(dir, t.x, t.y, 4, false, l, mie, thr, thr_dm);
    ap_l[k] = l;
    ap_mie[k] = mie;
    ap_thr[k] = thr;
    ap_thr_dm[k] = thr_dm;
    GroupMemoryBarrierWithGroupSync();
    l = float3(0.0, 0.0, 0.0);
    mie = float3(0.0, 0.0, 0.0);
    thr = float3(1.0, 1.0, 1.0);
    thr_dm = float3(1.0, 1.0, 1.0);
    for (uint j = 0; j <= k; j++)
    {
        l += thr_dm * ap_l[j];
        mie += thr_dm * ap_mie[j];
        thr *= ap_thr[j];
        thr_dm *= ap_thr_dm[j];
    }
    ap_inscatter_out.Store(uint3(gid.xy, k), float4(l * atmo_frame.solar.rgb, 1.0));
    ap_inscatter_out.Store(uint3(gid.xy, k + uint(AP_SLICES)), float4(mie * atmo_frame.solar.rgb, 1.0));
    ap_transmittance_out.Store(uint3(gid.xy, k), float4(thr, 1.0));
}

// One thread per froxel column (32 x 32), marching its 32 slices in order: each slice
// continues the previous one's integral, 4 samples per slice.
[shader("compute")]
[numthreads(8, 8, 1)]
void ap_volume_old(uint3 id : SV_DispatchThreadID)
{
    if (id.x >= uint(AP_SLICES) || id.y >= uint(AP_SLICES))
        return;
    float2 uv = (float2(id.xy) + 0.5) / AP_SLICES;
    float4 wp = mul(atmo_frame.inv_view_proj, float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 1.0, 1.0));
    float3 dir = normalize(wp.xyz / wp.w);
    float3 l = float3(0.0, 0.0, 0.0);
    float3 mie = float3(0.0, 0.0, 0.0);
    float3 thr = float3(1.0, 1.0, 1.0);
    float3 thr_dm = float3(1.0, 1.0, 1.0);
    float t_prev = 0.0;
    for (uint k = 0; k < uint(AP_SLICES); k++)
    {
        float f = (float(k) + 1.0) / AP_SLICES;
        float t = AP_RANGE_KM * f * f;
        ap_integrate_parts(dir, t_prev, t, 4, false, l, mie, thr, thr_dm);
        t_prev = t;
        ap_inscatter_out.Store(uint3(id.xy, k), float4(l * atmo_frame.solar.rgb, 1.0));
        ap_inscatter_out.Store(uint3(id.xy, k + uint(AP_SLICES)), float4(mie * atmo_frame.solar.rgb, 1.0));
        ap_transmittance_out.Store(uint3(id.xy, k), float4(thr, 1.0));
    }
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
