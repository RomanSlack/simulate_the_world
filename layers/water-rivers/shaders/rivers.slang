// water.rivers: river pixels over color.hdr (water-rivers-0004). Temporary own full-screen
// pass drawn right after water-lakes' water.surface, so the lakes shader is not edited; it
// uses the same river_at module (set 2) that water.surface will call (ADR 0033 review
// notes), and folds into that pass once both are measured.
//
// Per pixel: the terrain point from vis.depth; river_at (coverage, surface, depth, velocity)
// from the baked segments; then
//   - surface normal = resolved slopes: bed-locked standing waves along the flow with
//     wavelength 2 pi D F^2 / (1 + F^2 / 3) (Muraro et al. 2021; none below 0.23 m/s), and
//     turbulence advected with the flow by
//     a two-phase flow map (Vlachos 2010); every component fades out below 2 px per
//     wavelength and its slope variance moves into the BRDF (ocean Decision 4 budget, ADR 0010);
//   - glint (shared Cox-Munk BRDF) + mean Fresnel x sky in the mirror direction + upwelling;
//   - whitewater from the energy dissipation rate g S U (Ulseth et al. 2019; coverage fitted
//     to Dufficy, Eaton and Moore 2024), advected;
//   - the bed seen through the water: the terrain already in color.hdr, attenuated by
//     (1 - Fresnel) x transmittance (green band) through blending; a = coverage x (1 - that).
// Every amplitude comes from the slope budget of river_at and the sources in
// docs/research/creek-surface-optics.md (water-rivers-0010); UNVERIFIED parts are marked.

import water_surface;
#define ATMOSPHERE_SET 1
#include "atmosphere_frame.slang"
#include "river_surface.slang"

struct RiverPassFrame
{
    float4x4 inv_view_proj; // camera-relative clip -> position (m)
    float4 cam;             // xyz: camera ECEF (f32); w: pre_exposure
    float4 sun;             // xyz: unit direction to the sun; w: 1 applies light.sun_vis
    float4 misc;            // x: px angle (rad); y: time (s, mod 2048); z: debug (1 = coverage); w: footprint mode (0 isotropic as 0004, 1 anisotropic)
    float4 rrs;             // rgb: deep band Rrs (1/sr); w: n_water
    float4 k;               // rgb: band a + bb (1/m); w: whitewater onset, dissipation g S U (W/kg)
    float4 up_c;            // xyz: geodetic up at the camera; w: radius of curvature + camera height (m)
    float4 cam_h;           // x: camera ellipsoidal height (m); yzw: 0
};

[[vk::binding(0, 0)]] ConstantBuffer<RiverPassFrame> pf;
[[vk::binding(1, 0)]] Texture2D<float> depth_tex;
[[vk::binding(2, 0)]] Texture2D<float> sun_vis;

static const float G = 9.80665;
static const float TAU = 6.28318530718;

struct VsOut
{
    float4 pos : SV_Position;
};

[shader("vertex")]
VsOut vs_full(uint vid : SV_VulkanVertexID)
{
    VsOut o;
    float2 uv = float2((vid << 1) & 2, vid & 2);
    o.pos = float4(uv * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

uint hash3(int2 p, uint s)
{
    uint h = uint(p.x) * 0x8da6b343u ^ uint(p.y) * 0xd8163841u ^ (s + 0x9e3779b9u) * 0xcb1ab31fu;
    h ^= h >> 16;
    h *= 0x7feb352du;
    h ^= h >> 15;
    h *= 0x846ca68bu;
    h ^= h >> 16;
    return h;
}

// Gradient noise value and analytic derivative (quintic), planet-fixed plane coordinates.
float3 gnoise(float2 x, uint s)
{
    float2 i = floor(x);
    float2 f = x - i;
    float2 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    float2 du = 30.0 * f * f * (f * (f - 2.0) + 1.0);
    int2 p = int2(i);
    float3 r = 0.0;
    float v[4];
    float2 gs[4];
    [ForceUnroll]
    for (int k = 0; k < 4; k++)
    {
        int2 o = int2(k & 1, k >> 1);
        float a = float(hash3(p + o, s) & 0xffffu) / 65536.0 * TAU;
        float2 g = float2(cos(a), sin(a));
        gs[k] = g;
        v[k] = dot(g, f - float2(o));
    }
    float va = v[0], vb = v[1], vc = v[2], vd = v[3];
    float val = va + u.x * (vb - va) + u.y * (vc - va) + u.x * u.y * (va - vb - vc + vd);
    float2 grad = lerp(lerp(gs[0], gs[1], u.x), lerp(gs[2], gs[3], u.x), u.y)
        + du * float2(u.y * (va - vb - vc + vd) + (vb - va), u.x * (va - vb - vc + vd) + (vc - va));
    return float3(val, grad);
}

// Threshold on gnoise's value above which a fraction f of the plane lies: quantiles of this
// noise measured on 2e6 samples (sd 0.216, range +-0.69; water-rivers-0010), symmetric about
// f = 0.5. smoothstep(t - 0.05, t + 0.05) keeps the mean within 0.001 of f.
float foam_threshold(float f)
{
    float g = min(f, 1.0 - f);
    float t;
    if (g < 0.02)
        t = lerp(0.69, 0.4315, g / 0.02);
    else if (g < 0.05)
        t = lerp(0.4315, 0.3624, (g - 0.02) / 0.03);
    else if (g < 0.1)
        t = lerp(0.3624, 0.2869, (g - 0.05) / 0.05);
    else if (g < 0.2)
        t = lerp(0.2869, 0.1881, (g - 0.1) / 0.1);
    else if (g < 0.3)
        t = lerp(0.1881, 0.1221, (g - 0.2) / 0.1);
    else
        t = lerp(0.1221, 0.0, (g - 0.3) / 0.2);
    return f < 0.5 ? t : -t;
}

// Mean Fresnel of a rough surface (Bruneton, Neyret and Holzschuch 2010, eq. 12 fit), as
// water-lakes uses.
float mean_fresnel(float cos_v, float sigma2)
{
    float s = sqrt(sigma2);
    return pow(1.0 - clamp(cos_v, 0.0, 1.0), 5.0 * exp(-2.69 * s)) / (1.0 + 22.7 * pow(s, 1.5));
}

// Turbulence slopes (plane axes) advected with velocity vel through a two-phase flow map:
// two copies of the noise displaced by vel x t_k, offset by half a period and cross-faded,
// so the pattern moves with the water and never stretches. lam: wavelength (m).
float2 flow_slopes(float2 p, float2 vel, float lam, float t, uint seed)
{
    const float PERIOD = 2.0; // s
    float2 s = 0.0;
    [ForceUnroll]
    for (uint k = 0; k < 2; k++)
    {
        float ph = frac(t / PERIOD + 0.5 * float(k));
        float w = 1.0 - abs(2.0 * ph - 1.0);
        float2 q = (p - vel * (ph * PERIOD)) / lam;
        uint cyc = uint(floor(t / PERIOD + 0.5 * float(k)));
        float3 n = gnoise(q + float2(float(cyc & 7u) * 17.31, 0.0), seed + k);
        s += w * n.yz;
    }
    return s; // per unit amplitude per wavelength (d(noise)/d(q))
}

[shader("fragment")]
float4 fs_rivers(VsOut i) : SV_Target0
{
    int2 px = int2(i.pos.xy);
    float d = depth_tex.Load(int3(px, 0));
    if (d <= 0.0)
        discard; // sky (reversed Z)
    uint w, h;
    depth_tex.GetDimensions(w, h);
    float2 uv = (float2(px) + 0.5) / float2(w, h);
    float4 c = mul(pf.inv_view_proj, float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0));
    float3 rel = c.xyz / c.w;
    float dist = length(rel);
    float foot = dist * pf.misc.x;
    // At grazing views a pixel covers 1 / sin(elevation) more ground along the view than
    // across it; an isotropic footprint point-samples thin creeks along the view and they
    // break into dashes (water-rivers-0009). misc.w: 0 isotropic (as 0004), 1 anisotropic.
    RiverFootprint fp = river_pixel_footprint(rel, pf.misc.x, pf.up_c.xyz);
    if (pf.misc.w < 0.5)
        fp = river_footprint_iso(foot);
    RiverSample s = river_at_fp(rel, fp);
    if (s.coverage <= 0.002)
        discard;
    // Height test: only the ground of the channel takes water, not grass, trees or a bridge
    // standing in it. The pixel's ellipsoidal height from the camera's (lakes do the same):
    // exact to about 1 cm at 5 km. Tolerance grows with the footprint, because coarse
    // terrain levels stand off the lidar surface by more at a distance.
    float up_off = dot(rel, pf.up_c.xyz);
    float hor2 = max(dot(rel, rel) - up_off * up_off, 0.0);
    float h_px = pf.cam_h.x + up_off - hor2 / (2.0 * pf.up_c.w);
    float tol = 0.3 + 1.0 * foot;
    s.coverage *= 1.0 - smoothstep(tol, 2.0 * tol, h_px - s.surface_h);
    if (s.coverage <= 0.002)
        discard;
    if (pf.misc.z > 0.5 && pf.misc.z < 1.5)
        return float4(float3(0.0, 1.0, 1.0) * 1e3 * pf.cam.w * s.coverage, s.coverage); // STW_RIVERS_DEBUG=1

    // Local frame (geodetic up at the pixel) and the plane axes in it.
    float3 p = pf.cam.xyz + rel;
    float lon = atan2(p.y, p.x);
    float lat = atan2(p.z, length(p.xy) * (1.0 - 0.00669437999014));
    float3 n = float3(cos(lat) * cos(lon), cos(lat) * sin(lon), sin(lat));
    float3 east = normalize(float3(-p.y, p.x, 0.0));
    float3 north = cross(n, east);
    float2 pe = float2(dot(river_frame.east.xyz, east), dot(river_frame.east.xyz, north));
    float2 pn = float2(dot(river_frame.north.xyz, east), dot(river_frame.north.xyz, north));
    float2 q = river_plane(rel); // plane position (m), planet-fixed
    float2 vel = s.velocity;     // plane axes
    float speed = length(vel);
    float2 fdir = speed > 1e-4 ? vel / speed : float2(cos(s.azimuth), sin(s.azimuth));
    float2 fcross = float2(-fdir.y, fdir.x);
    float t = pf.misc.y;

    // Slope budget: total from river_at (placeholder until fitted), resolved parts subtracted.
    float sv_total = s.s_up + s.s_cross;
    float2 slope = 0.0; // resolved slopes in plane axes
    float resolved = 0.0;
    // 1. Standing waves, locked to the bed: l0 = 2 pi D F^2 / (1 + F^2 / 3) (Muraro et al.
    // 2021, Eq. 6) with the segment's section means. Never scale the km-sized plane coordinate
    // by a length that varies in space: neighbouring pixels land thousands of periods apart
    // (per-pixel speckle, found in 0010). None below 0.23 m/s (gravity-capillary minimum phase
    // speed). They carry the stationary-wave slope variance of river_at.
    // The phase is the baked wave-cycle coordinate (water-rivers-0011, format /2): it integrates
    // ds / l0 along the chain, so it runs on across segment joints and reaches.
    float lam = s.wave_len;
    float2 sn = float2(s.chain_s, s.across_m); // along-channel coordinates (m)
    if (speed > 0.23)
    {
        float keep = saturate((lam / max(foot, 1e-3) - 2.0) * 0.5);
        float amp = sqrt(2.0 * max(s.s_up - RIVER_SHORT_WAVE_MSS, 0.0)); // cos amplitude of the rms slope
        float3 mod = gnoise(sn / 4.0, 7u); // crest bending and patchiness, bed-fixed
        float ph = TAU * s.wave_cyc + 2.0 * mod.x;
        float env = saturate(0.6 + mod.x);
        slope += keep * amp * env * cos(ph) * fdir;
        resolved += keep * 0.5 * amp * amp * env * env;
    }
    // 2. Short waves and boils advected with the flow, two octaves (0.6 m and 0.18 m) sharing
    // the short-wave variance of river_at (2 x RIVER_SHORT_WAVE_MSS) 0.7 / 0.3.
    float lam_t = 0.6;
    [ForceUnroll]
    for (uint o = 0; o < 2; o++)
    {
        float keep = saturate((lam_t / max(foot, 1e-3) - 2.0) * 0.5);
        float amp = sqrt(4.0 * 2.0 * RIVER_SHORT_WAVE_MSS * (o == 0u ? 0.7 : 0.3)) * saturate(speed / 0.5);
        slope += keep * amp * flow_slopes(q, vel, lam_t, t, 11u + 2u * o);
        resolved += keep * 0.25 * amp * amp;
        lam_t *= 0.3;
    }
    float sv = max(sv_total - resolved, 1e-3);
    float3 s2 = float3(0.5 * sv, 0.5 * sv, 0.0);

    // Normal from the resolved slopes (plane axes -> local east/north).
    float2 sl = slope.x * pe + slope.y * pn;
    float3 m = normalize(-sl.x * east - sl.y * north + n);
    float3 vw = -rel / dist;
    float3 lw = pf.sun.xyz;
    float3 mt = normalize(cross(north, m));
    float3 mb = cross(m, mt);
    float3 v = float3(dot(vw, mt), dot(vw, mb), max(dot(vw, m), 1e-4));
    float3 l = float3(dot(lw, mt), dot(lw, mb), dot(lw, m));

    // Light.
    float vis = pf.sun.w > 0.5 ? saturate(sun_vis.Load(int3(px, 0))) : 1.0;
    float3 e_sun = sun_radiance(rel) * vis;
    float3 e_sky = sky_irradiance(n);
    float n_w = pf.rrs.w;
    float glint = l.z > 0.0 ? water_brdf_glint(n_w, s2, l, v) * l.z : 0.0;
    float3 rw = reflect(-vw, m);
    rw = normalize(rw + n * max(0.02 - dot(rw, n), 0.0)); // keep the mirror ray above the horizon
    float f = mean_fresnel(v.z, sv);
    float3 l_sky = sky_radiance(rw);
    float cl = max(dot(lw, n), 0.0);
    float cs_w = sqrt(max(1.0 - (1.0 - l.z * l.z) / (n_w * n_w), 0.0));
    float cv_w = sqrt(max(1.0 - (1.0 - v.z * v.z) / (n_w * n_w), 0.0));
    float depth = max(s.depth_m, 0.01);
    float3 path = depth * (1.0 / max(cs_w, 0.05) + 1.0 / max(cv_w, 0.05));
    float3 tr = exp(-pf.k.rgb * path);
    float3 e_d = e_sun * cl + e_sky;
    float3 up_deep = pf.rrs.rgb * e_d * (1.0 - tr); // water column only; the bed comes from color.hdr

    // Whitewater: mean coverage from the energy dissipation rate eD = g S U (W/kg), onset
    // pf.k.w = 0.02 (bubble-mediated gas exchange, Ulseth et al. 2019, UNVERIFIED value), fit
    // f = 1 - exp(-(eD - 0.02) / 0.4) to step-pool and cascade reaches (Dufficy, Eaton and Moore
    // 2024: 0.53 to 0.70 at eD 0.42, 0.83 to 0.96 at 0.65). Plane-bed reaches (S < 0.02,
    // Montgomery and Buffington 1997) reach only 0.05 to 0.25 (UNVERIFIED): scaled to 0.15.
    // Patches of a fixed 0.5 m cell (about half the standing wavelength at Big Cottonwood's
    // canyon mouth, l0 1.1 m) in along-channel coordinates, advected shear-free along the chain
    // with the section velocity (no flow-map reset, so no pop; the time wraps every 2,048 s);
    // the threshold puts the pattern's mean at f (foam_threshold), and far away the mean is
    // drawn directly. The shape of whitewater is reworked in water-rivers-0010.
    float e_diss = G * s.slope * speed;
    float bedform = lerp(0.15, 1.0, smoothstep(0.02, 0.04, s.slope));
    float foam_mean = (1.0 - exp(-max(e_diss - pf.k.w, 0.0) / 0.4)) * bedform;
    const float cell = 0.5;
    float3 fn = gnoise(float2(s.chain_s - s.u_mean * t, s.across_m) / cell, 41u);
    float th = foam_threshold(foam_mean);
    float foam = foam_mean > 1e-4 ? smoothstep(th - 0.05, th + 0.05, fn.x) : 0.0;
    float keep_foam = saturate((cell / max(foot, 1e-3) - 2.0) * 0.5);
    foam = lerp(foam_mean, foam, keep_foam);
    // Albedo of fully aerated water 0.38 (0.36 to 0.4; Richards and Moore 2011 via Dufficy 2024).
    float3 foam_rad = 0.38 / 3.14159265 * e_d;

    float3 water = glint * e_sun + f * l_sky + (1.0 - f) * up_deep;
    // Bed radiance is already in color.hdr (dry terrain shading): attenuated by the surface
    // transmission, the water column (green band) and wetting, which darkens a rough
    // mineral surface to about 0.6 of its dry albedo (Twomey, Bohren and Mergenthaler 1986,
    // Applied Optics 25(3), 431-437; Lekner and Dorf 1988).
    if (pf.misc.z > 1.5) // STW_RIVERS_DEBUG=2: whitewater fraction (red) and its mean (green)
        return float4(float3(foam, foam_mean, 0.0) * 1e3 * pf.cam.w * s.coverage, s.coverage);
    float bed_t = (1.0 - f) * tr.g * 0.6;
    float3 rad = lerp(water, foam_rad, foam);
    float bed_w = lerp(bed_t, 0.0, foam);
    float a = s.coverage * (1.0 - bed_w);
    // premultiplied: dst = src.rgb + dst x (1 - a)
    return float4(rad * pf.cam.w * s.coverage, a);
}
