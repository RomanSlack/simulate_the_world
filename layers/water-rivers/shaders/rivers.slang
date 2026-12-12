// water.rivers: river pixels over color.hdr (water-rivers-0004). Temporary own full-screen
// pass drawn right after water-lakes' water.surface, so the lakes shader is not edited; it
// uses the same river_at module (set 2) that water.surface will call (ADR 0033 review
// notes), and folds into that pass once both are measured.
//
// Per pixel: the terrain point from vis.depth; river_at (coverage, surface, depth, velocity)
// from the baked segments; then
//   - surface normal = resolved slopes: bed-locked standing waves along the flow with
//     wavelength 2 pi v^2 / g (none below 0.23 m/s), and turbulence advected with the flow by
//     a two-phase flow map (Vlachos 2010); every component fades out below 2 px per
//     wavelength and its slope variance moves into the BRDF (ocean Decision 4 budget, ADR 0010);
//   - glint (shared Cox-Munk BRDF) + mean Fresnel x sky in the mirror direction + upwelling;
//   - foam from unit stream power, advected;
//   - the bed seen through the water: the terrain already in color.hdr, attenuated by
//     (1 - Fresnel) x transmittance (green band) through blending; a = coverage x (1 - that).
// Amplitudes are first cuts, UNMEASURED (README log); the physics constants are not.

import water_surface;
#define ATMOSPHERE_SET 1
#include "atmosphere_frame.slang"
#include "river_surface.slang"

struct RiverPassFrame
{
    float4x4 inv_view_proj; // camera-relative clip -> position (m)
    float4 cam;             // xyz: camera ECEF (f32); w: pre_exposure
    float4 sun;             // xyz: unit direction to the sun; w: 1 applies light.sun_vis
    float4 misc;            // x: px angle (rad); y: time (s, mod 2048); z: debug (1 = coverage); w: footprint mode (0004 isotropic, 1 area-matched, 2 major axis)
    float4 rrs;             // rgb: deep band Rrs (1/sr); w: n_water
    float4 k;               // rgb: band a + bb (1/m); w: foam stream power onset (W/m2)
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
    // break into dashes (water-rivers-0009). misc.w: 0 isotropic, 1 area-matched
    // (foot / sqrt(sin)), 2 major axis (foot / sin). Capped at 40 x.
    float sin_g = max(abs(dot(rel, pf.up_c.xyz)) / max(dist, 1e-3), 0.025);
    float foot_cov = pf.misc.w < 0.5 ? foot : (pf.misc.w < 1.5 ? foot / sqrt(sin_g) : foot / sin_g);
    RiverSample s = river_at(rel, foot_cov);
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
    if (pf.misc.z > 0.5)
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
    // 1. Standing waves, locked to the bed: lambda = 2 pi v^2 / g (deep-water dispersion with
    // phase speed equal to the flow), none below 0.23 m/s (gravity-capillary minimum phase speed).
    if (speed > 0.23)
    {
        float lam = TAU * speed * speed / G;
        float keep = saturate((lam / max(foot, 1e-3) - 2.0) * 0.5);
        float amp = 0.12 * saturate((speed - 0.23) / 0.6); // slope amplitude, UNMEASURED
        float a = dot(q, fdir);
        float3 mod = gnoise(q / max(4.0 * lam, 0.5), 7u); // crest bending and patchiness, bed-fixed
        float ph = TAU * a / lam + 2.0 * mod.x;
        float env = saturate(0.6 + mod.x);
        slope += keep * amp * env * cos(ph) * fdir;
        resolved += keep * 0.5 * amp * amp * env * env;
    }
    // 2. Turbulence advected with the flow, two octaves (0.6 m and 0.18 m).
    float lam_t = 0.6;
    [ForceUnroll]
    for (uint o = 0; o < 2; o++)
    {
        float keep = saturate((lam_t / max(foot, 1e-3) - 2.0) * 0.5);
        float amp = 0.05 * (0.5 + s.depth_m) / (1.0 + float(o)) * saturate(speed / 0.5); // UNMEASURED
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

    // Foam: where the local dissipation scale v^3 / d passes the onset pf.k.w (m^2/s^3,
    // UNMEASURED first cut); patches advected with the flow.
    float diss = speed * speed * speed / max(depth, 0.05);
    float foam_amt = saturate((diss - pf.k.w) / (3.0 * pf.k.w));
    float2 fs = flow_slopes(q, vel, 0.9, t, 31u);
    float3 fn = gnoise((q - vel * frac(t / 8.0) * 8.0) / 0.35, 41u);
    float foam = saturate(2.0 * foam_amt) * smoothstep(0.15, 0.45, fn.x + 0.1 * length(fs) + 0.3 * (foam_amt - 0.5));
    float keep_foam = saturate((0.35 / max(foot, 1e-3) - 2.0) * 0.5);
    foam = lerp(saturate(2.0 * foam_amt) * 0.4, foam, keep_foam); // about the mean of the pattern, far away
    float3 foam_rad = 0.75 / 3.14159265 * e_d;

    float3 water = glint * e_sun + f * l_sky + (1.0 - f) * up_deep;
    // Bed radiance is already in color.hdr (dry terrain shading): attenuated by the surface
    // transmission, the water column (green band) and wetting, which darkens a rough
    // mineral surface to about 0.6 of its dry albedo (Twomey, Bohren and Mergenthaler 1986,
    // Applied Optics 25(3), 431-437; Lekner and Dorf 1988).
    float bed_t = (1.0 - f) * tr.g * 0.6;
    float3 rad = lerp(water, foam_rad, foam);
    float bed_w = lerp(bed_t, 0.0, foam);
    float a = s.coverage * (1.0 - bed_w);
    // premultiplied: dst = src.rgb + dst x (1 - a)
    return float4(rad * pf.cam.w * s.coverage, a);
}
